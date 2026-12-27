//! Bounded interpreter for verified MIR.
//!
//! The interpreter is the executable semantic reference for the numeric runtime.
//! It deliberately rejects unsupported operations instead of silently coercing
//! values or invoking host-language undefined behaviour.
use std::collections::HashMap;

use num_bigint::BigInt;
use num_traits::ToPrimitive;

use super::{
    BlockId, MirBlock, MirContractExpr, MirContractExprKind, MirContractKind, MirFunction,
    MirInstruction, MirOperation, MirProgram, MirTerminator, MirType, ValueId,
};
use crate::Span;
use crate::numeric::{NumericContract, NumericType, OverflowMode, RoundingMode};
use crate::numeric_runtime::{
    BigInteger, FloatStatus, NumericOperator, NumericRuntimeError, NumericValue,
    complex::{Complex64, Complex128},
    decimal::{DecimalContext, DecimalFormat, DecimalRounding, DecimalStatus, DecimalValue},
    float::BinaryFloat,
    quantized::{Quantized, QuantizedDType},
    value::integer_value_in_range,
};

#[derive(Debug, Clone, PartialEq)]
pub enum RuntimeValue {
    Unit,
    Boolean(bool),
    Text(String),
    Numeric(NumericValue),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExecutionReport {
    pub value: RuntimeValue,
    pub decimal_status: DecimalStatus,
    pub float_status: FloatStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExecutionLimits {
    pub max_steps: u64,
    pub max_call_depth: usize,
    /// Maximum estimated bits retained across all active MIR frames.
    pub max_total_numeric_bits: u64,
    /// Maximum estimated bits in any single numeric value.
    pub max_numeric_bits: u64,
    /// Maximum estimated live MIR value storage, including text and numeric payloads.
    pub max_memory_bytes: u64,
}

impl Default for ExecutionLimits {
    fn default() -> Self {
        Self {
            max_steps: 1_000_000,
            max_call_depth: 128,
            max_numeric_bits: 1_000_000,
            max_total_numeric_bits: 64_000_000,
            max_memory_bytes: 64 * 1024 * 1024,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionError {
    pub function: String,
    pub block: Option<BlockId>,
    pub span: Span,
    pub message: String,
}

impl std::fmt::Display for ExecutionError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "runtime error in {} at {}..{}: {}",
            self.function, self.span.start, self.span.end, self.message
        )
    }
}

impl std::error::Error for ExecutionError {}

struct ExecutionSite<'a> {
    function: &'a MirFunction,
    block: BlockId,
    span: Span,
    depth: usize,
}

struct ValueInsertionSite<'a> {
    function: &'a str,
    block: BlockId,
    span: Span,
}

struct Interpreter<'a> {
    program: &'a MirProgram,
    remaining_steps: u64,
    limits: ExecutionLimits,
    decimal_status: DecimalStatus,
    float_status: FloatStatus,
    numeric_bits_in_use: u64,
    memory_bytes_in_use: u64,
}

impl<'a> Interpreter<'a> {
    fn error(
        function: &str,
        block: Option<BlockId>,
        span: Span,
        message: impl Into<String>,
    ) -> ExecutionError {
        ExecutionError {
            function: function.to_owned(),
            block,
            span,
            message: message.into(),
        }
    }

    fn tick(&mut self, function: &str, block: BlockId, span: Span) -> Result<(), ExecutionError> {
        if self.remaining_steps == 0 {
            return Err(Self::error(
                function,
                Some(block),
                span,
                "execution step budget exhausted",
            ));
        }
        self.remaining_steps -= 1;
        Ok(())
    }

    fn numeric_bits(value: &RuntimeValue) -> u64 {
        match value {
            RuntimeValue::Numeric(value) => value.estimated_bits(),
            RuntimeValue::Unit | RuntimeValue::Boolean(_) | RuntimeValue::Text(_) => 0,
        }
    }

    fn value_memory_bytes(value: &RuntimeValue) -> u64 {
        let overhead = std::mem::size_of::<RuntimeValue>()
            .saturating_add(std::mem::size_of::<ValueId>())
            .saturating_add(2 * std::mem::size_of::<usize>()) as u64;
        let payload = match value {
            RuntimeValue::Text(value) => value.capacity() as u64,
            RuntimeValue::Numeric(value) => value.estimated_bits().div_ceil(8),
            RuntimeValue::Unit | RuntimeValue::Boolean(_) => 0,
        };
        overhead.saturating_add(payload)
    }

    fn text_memory_bytes(length: usize) -> u64 {
        let overhead = std::mem::size_of::<RuntimeValue>()
            .saturating_add(std::mem::size_of::<ValueId>())
            .saturating_add(2 * std::mem::size_of::<usize>()) as u64;
        overhead.saturating_add(length as u64)
    }

    fn check_memory_budget(
        &self,
        additional_bytes: u64,
        function: &str,
        block: Option<BlockId>,
        span: Span,
    ) -> Result<(), ExecutionError> {
        if self.memory_bytes_in_use.saturating_add(additional_bytes) > self.limits.max_memory_bytes
        {
            return Err(Self::error(
                function,
                block,
                span,
                "runtime memory budget exceeded",
            ));
        }
        Ok(())
    }

    fn reserve_memory_bytes(
        &mut self,
        bytes: u64,
        frame_bytes: &mut u64,
        function: &str,
        block: Option<BlockId>,
        span: Span,
    ) -> Result<(), ExecutionError> {
        self.check_memory_budget(bytes, function, block, span)?;
        self.memory_bytes_in_use = self.memory_bytes_in_use.saturating_add(bytes);
        *frame_bytes = (*frame_bytes).saturating_add(bytes);
        Ok(())
    }

    fn preflight_block_transfer(
        &self,
        values: &HashMap<ValueId, RuntimeValue>,
        target: &MirBlock,
        arguments: &[ValueId],
        function: &str,
        block: BlockId,
        span: Span,
    ) -> Result<(), ExecutionError> {
        let replaced_bytes = target
            .parameters
            .iter()
            .filter_map(|(id, _)| values.get(id))
            .map(Self::value_memory_bytes)
            .fold(0_u64, u64::saturating_add);
        let incoming_bytes = arguments
            .iter()
            .filter_map(|id| values.get(id))
            .map(Self::value_memory_bytes)
            .fold(0_u64, u64::saturating_add);
        let projected = self
            .memory_bytes_in_use
            .saturating_sub(replaced_bytes)
            .saturating_add(incoming_bytes);
        let peak = self.memory_bytes_in_use.saturating_add(incoming_bytes);
        if projected > self.limits.max_memory_bytes || peak > self.limits.max_memory_bytes {
            return Err(Self::error(
                function,
                Some(block),
                span,
                "runtime memory budget exceeded",
            ));
        }
        Ok(())
    }

    fn preflight_result_memory(
        &self,
        values: &HashMap<ValueId, RuntimeValue>,
        instruction: &MirInstruction,
        function: &str,
        block: BlockId,
    ) -> Result<(), ExecutionError> {
        let (result_bytes, temporary_bytes) = match &instruction.operation {
            MirOperation::Text(value) => (Some(Self::text_memory_bytes(value.len())), 0),
            MirOperation::Copy(source) => (values.get(source).map(Self::value_memory_bytes), 0),
            MirOperation::Binary {
                operator,
                left,
                right,
                ..
            } if operator.as_str() == "+" => match (values.get(left), values.get(right)) {
                (Some(RuntimeValue::Text(left)), Some(RuntimeValue::Text(right))) => (
                    Some(Self::text_memory_bytes(
                        left.len().saturating_add(right.len()),
                    )),
                    Self::text_memory_bytes(left.len())
                        .saturating_add(Self::text_memory_bytes(right.len())),
                ),
                _ => (None, 0),
            },
            MirOperation::Call { arguments, .. } => {
                let arguments_bytes = arguments
                    .iter()
                    .filter_map(|id| values.get(id))
                    .map(Self::value_memory_bytes)
                    .fold(0_u64, u64::saturating_add);
                self.check_memory_budget(arguments_bytes, function, Some(block), instruction.span)?;
                (None, 0)
            }
            _ => (None, 0),
        };
        if let Some(result_bytes) = result_bytes {
            let replaced_bytes = values
                .get(&instruction.result)
                .map_or(0, Self::value_memory_bytes);
            let projected = self
                .memory_bytes_in_use
                .saturating_sub(replaced_bytes)
                .saturating_add(result_bytes);
            let peak = self
                .memory_bytes_in_use
                .saturating_add(temporary_bytes)
                .saturating_add(result_bytes);
            if projected > self.limits.max_memory_bytes || peak > self.limits.max_memory_bytes {
                return Err(Self::error(
                    function,
                    Some(block),
                    instruction.span,
                    "runtime memory budget exceeded",
                ));
            }
        }
        Ok(())
    }

    fn reserve_numeric_bits(
        &mut self,
        bits: u64,
        frame_bits: &mut u64,
        function: &str,
        block: Option<BlockId>,
        span: Span,
    ) -> Result<(), ExecutionError> {
        let projected = self.numeric_bits_in_use.saturating_add(bits);
        if projected > self.limits.max_total_numeric_bits {
            return Err(Self::error(
                function,
                block,
                span,
                "total numeric bit budget exceeded",
            ));
        }
        self.numeric_bits_in_use = projected;
        *frame_bits = (*frame_bits).saturating_add(bits);
        Ok(())
    }

    fn insert_value(
        &mut self,
        values: &mut HashMap<ValueId, RuntimeValue>,
        frame_bits: &mut u64,
        frame_memory_bytes: &mut u64,
        id: ValueId,
        value: RuntimeValue,
        site: ValueInsertionSite<'_>,
    ) -> Result<(), ExecutionError> {
        let previous_bits = values.get(&id).map_or(0, Self::numeric_bits);
        let next_bits = Self::numeric_bits(&value);
        let previous_memory = values.get(&id).map_or(0, Self::value_memory_bytes);
        let next_memory = Self::value_memory_bytes(&value);
        let projected_bits = self
            .numeric_bits_in_use
            .saturating_sub(previous_bits)
            .saturating_add(next_bits);
        let projected_memory = self
            .memory_bytes_in_use
            .saturating_sub(previous_memory)
            .saturating_add(next_memory);
        if projected_bits > self.limits.max_total_numeric_bits {
            return Err(Self::error(
                site.function,
                Some(site.block),
                site.span,
                "total numeric bit budget exceeded",
            ));
        }
        if projected_memory > self.limits.max_memory_bytes {
            return Err(Self::error(
                site.function,
                Some(site.block),
                site.span,
                "runtime memory budget exceeded",
            ));
        }
        self.numeric_bits_in_use = projected_bits;
        self.memory_bytes_in_use = projected_memory;
        *frame_bits = (*frame_bits)
            .saturating_sub(previous_bits)
            .saturating_add(next_bits);
        *frame_memory_bytes = (*frame_memory_bytes)
            .saturating_sub(previous_memory)
            .saturating_add(next_memory);
        values.insert(id, value);
        Ok(())
    }

    fn execute_function(
        &mut self,
        name: &str,
        arguments: Vec<RuntimeValue>,
        depth: usize,
    ) -> Result<RuntimeValue, ExecutionError> {
        let mut frame_numeric_bits = 0;
        let mut frame_memory_bytes = 0;
        let result = self.execute_function_inner(
            name,
            arguments,
            depth,
            &mut frame_numeric_bits,
            &mut frame_memory_bytes,
        );
        self.numeric_bits_in_use = self.numeric_bits_in_use.saturating_sub(frame_numeric_bits);
        self.memory_bytes_in_use = self.memory_bytes_in_use.saturating_sub(frame_memory_bytes);
        result
    }

    fn execute_function_inner(
        &mut self,
        name: &str,
        arguments: Vec<RuntimeValue>,
        depth: usize,
        frame_numeric_bits: &mut u64,
        frame_memory_bytes: &mut u64,
    ) -> Result<RuntimeValue, ExecutionError> {
        if depth >= self.limits.max_call_depth {
            return Err(Self::error(
                name,
                None,
                Span::new(0, 0),
                "maximum call depth exceeded",
            ));
        }
        let function = self
            .program
            .functions
            .iter()
            .find(|candidate| candidate.name == name)
            .cloned()
            .ok_or_else(|| Self::error(name, None, Span::new(0, 0), "MIR function not found"))?;

        if arguments.len() != function.signature.parameters.len() {
            return Err(Self::error(
                name,
                None,
                Span::new(0, 0),
                "argument count does not match MIR signature",
            ));
        }
        for (argument, expected) in arguments.iter().zip(&function.signature.parameters) {
            if let RuntimeValue::Numeric(value) = argument
                && value.estimated_bits() > self.limits.max_numeric_bits
            {
                return Err(Self::error(
                    name,
                    None,
                    Span::new(0, 0),
                    "numeric value exceeds configured bit budget",
                ));
            }
            if !value_matches_type(argument, *expected) {
                return Err(Self::error(
                    name,
                    None,
                    Span::new(0, 0),
                    "argument type does not match MIR signature",
                ));
            }
        }
        let argument_bits = arguments
            .iter()
            .map(Self::numeric_bits)
            .fold(0_u64, u64::saturating_add);
        self.reserve_numeric_bits(
            argument_bits,
            frame_numeric_bits,
            name,
            None,
            Span::new(0, 0),
        )?;
        let argument_memory = arguments
            .iter()
            .map(Self::value_memory_bytes)
            .fold(0_u64, u64::saturating_add);
        self.reserve_memory_bytes(
            argument_memory,
            frame_memory_bytes,
            name,
            None,
            Span::new(0, 0),
        )?;

        for contract in function
            .contracts
            .iter()
            .filter(|contract| contract.kind == MirContractKind::Precondition)
        {
            let passed =
                self.eval_contract(&function, &contract.expression, &arguments, None, depth)?;
            if !matches!(passed, RuntimeValue::Boolean(true)) {
                return Err(Self::error(
                    name,
                    None,
                    contract.expression.span,
                    format!("precondition {} failed", contract.clause_index + 1),
                ));
            }
        }

        let _entry = function
            .blocks
            .get(function.entry.0 as usize)
            .ok_or_else(|| {
                Self::error(
                    name,
                    Some(function.entry),
                    Span::new(0, 0),
                    "entry block does not exist",
                )
            })?;
        let mut values = HashMap::<ValueId, RuntimeValue>::new();
        let mut block_id = function.entry;
        let incoming_memory = arguments
            .iter()
            .map(Self::value_memory_bytes)
            .fold(0_u64, u64::saturating_add);
        self.check_memory_budget(incoming_memory, name, None, Span::new(0, 0))?;
        let mut incoming = arguments.clone();
        loop {
            let block = function
                .blocks
                .get(block_id.0 as usize)
                .cloned()
                .ok_or_else(|| {
                    Self::error(
                        name,
                        Some(block_id),
                        Span::new(0, 0),
                        "control flow reached a missing block",
                    )
                })?;

            if !incoming.is_empty() || !block.parameters.is_empty() {
                if incoming.len() != block.parameters.len() {
                    return Err(Self::error(
                        name,
                        Some(block_id),
                        Span::new(0, 0),
                        "block argument count mismatch",
                    ));
                }
                for ((id, ty), value) in block.parameters.iter().zip(incoming.drain(..)) {
                    if !value_matches_type(&value, *ty) {
                        return Err(Self::error(
                            name,
                            Some(block_id),
                            Span::new(0, 0),
                            "block argument type mismatch",
                        ));
                    }
                    self.insert_value(
                        &mut values,
                        frame_numeric_bits,
                        frame_memory_bytes,
                        *id,
                        value,
                        ValueInsertionSite {
                            function: name,
                            block: block_id,
                            span: Span::new(0, 0),
                        },
                    )?;
                }
            }

            for instruction in &block.instructions {
                self.tick(name, block_id, instruction.span)?;
                self.preflight_result_memory(&values, instruction, name, block_id)?;
                let result = self.eval_operation(
                    ExecutionSite {
                        function: &function,
                        block: block_id,
                        span: instruction.span,
                        depth,
                    },
                    instruction.ty,
                    &instruction.operation,
                    &values,
                )?;
                if let RuntimeValue::Numeric(value) = &result
                    && value.estimated_bits() > self.limits.max_numeric_bits
                {
                    return Err(Self::error(
                        name,
                        Some(block_id),
                        instruction.span,
                        "numeric result exceeds configured bit budget",
                    ));
                }
                if !value_matches_type(&result, instruction.ty) {
                    return Err(Self::error(
                        name,
                        Some(block_id),
                        instruction.span,
                        "operation produced a value with an unexpected MIR type",
                    ));
                }
                self.insert_value(
                    &mut values,
                    frame_numeric_bits,
                    frame_memory_bytes,
                    instruction.result,
                    result,
                    ValueInsertionSite {
                        function: name,
                        block: block_id,
                        span: instruction.span,
                    },
                )?;
            }

            let terminator_span = block
                .instructions
                .last()
                .map_or(Span::new(0, 0), |instruction| instruction.span);
            self.tick(name, block_id, terminator_span)?;
            match block.terminator {
                MirTerminator::Jump {
                    target,
                    arguments: ids,
                } => {
                    let target_block = function.blocks.get(target.0 as usize).ok_or_else(|| {
                        Self::error(
                            name,
                            Some(block_id),
                            terminator_span,
                            "control flow reached a missing block",
                        )
                    })?;
                    self.preflight_block_transfer(
                        &values,
                        target_block,
                        &ids,
                        name,
                        block_id,
                        terminator_span,
                    )?;
                    incoming = lookup_values(&values, &ids).map_err(|message| {
                        Self::error(name, Some(block_id), terminator_span, message)
                    })?;
                    block_id = target;
                }
                MirTerminator::Branch {
                    condition,
                    then_target,
                    then_arguments,
                    else_target,
                    else_arguments,
                } => {
                    let condition = values.get(&condition).ok_or_else(|| {
                        Self::error(
                            name,
                            Some(block_id),
                            terminator_span,
                            "branch condition is undefined",
                        )
                    })?;
                    let (target, ids) = match condition {
                        RuntimeValue::Boolean(true) => (then_target, then_arguments),
                        RuntimeValue::Boolean(false) => (else_target, else_arguments),
                        _ => {
                            return Err(Self::error(
                                name,
                                Some(block_id),
                                terminator_span,
                                "branch condition is not Boolean",
                            ));
                        }
                    };
                    let target_block = function.blocks.get(target.0 as usize).ok_or_else(|| {
                        Self::error(
                            name,
                            Some(block_id),
                            terminator_span,
                            "control flow reached a missing block",
                        )
                    })?;
                    self.preflight_block_transfer(
                        &values,
                        target_block,
                        &ids,
                        name,
                        block_id,
                        terminator_span,
                    )?;
                    incoming = lookup_values(&values, &ids).map_err(|message| {
                        Self::error(name, Some(block_id), terminator_span, message)
                    })?;
                    block_id = target;
                }
                MirTerminator::Return(value_id) => {
                    let result = match value_id {
                        Some(id) => {
                            let value = values.get(&id).ok_or_else(|| {
                                Self::error(
                                    name,
                                    Some(block_id),
                                    terminator_span,
                                    "return value is undefined",
                                )
                            })?;
                            self.check_memory_budget(
                                Self::value_memory_bytes(value),
                                name,
                                Some(block_id),
                                terminator_span,
                            )?;
                            value.clone()
                        }
                        None => RuntimeValue::Unit,
                    };
                    if !value_matches_type(&result, function.signature.result) {
                        return Err(Self::error(
                            name,
                            Some(block_id),
                            terminator_span,
                            "return value does not match MIR signature",
                        ));
                    }
                    self.reserve_numeric_bits(
                        Self::numeric_bits(&result),
                        frame_numeric_bits,
                        name,
                        Some(block_id),
                        terminator_span,
                    )?;
                    self.reserve_memory_bytes(
                        Self::value_memory_bytes(&result),
                        frame_memory_bytes,
                        name,
                        Some(block_id),
                        terminator_span,
                    )?;
                    for contract in function
                        .contracts
                        .iter()
                        .filter(|contract| contract.kind == MirContractKind::Postcondition)
                    {
                        let passed = self.eval_contract(
                            &function,
                            &contract.expression,
                            &arguments,
                            Some(&result),
                            depth,
                        )?;
                        if !matches!(passed, RuntimeValue::Boolean(true)) {
                            return Err(Self::error(
                                name,
                                Some(block_id),
                                contract.expression.span,
                                format!("postcondition {} failed", contract.clause_index + 1),
                            ));
                        }
                    }
                    return Ok(result);
                }
                MirTerminator::Unreachable => {
                    return Err(Self::error(
                        name,
                        Some(block_id),
                        terminator_span,
                        "execution reached an unreachable MIR terminator",
                    ));
                }
            }
        }
    }

    fn lookup(
        values: &HashMap<ValueId, RuntimeValue>,
        id: ValueId,
        function: &str,
        block: BlockId,
        span: Span,
    ) -> Result<RuntimeValue, ExecutionError> {
        values.get(&id).cloned().ok_or_else(|| {
            Self::error(
                function,
                Some(block),
                span,
                format!("SSA value {} is undefined", id.0),
            )
        })
    }

    fn eval_operation(
        &mut self,
        site: ExecutionSite<'_>,
        result_type: MirType,
        operation: &MirOperation,
        values: &HashMap<ValueId, RuntimeValue>,
    ) -> Result<RuntimeValue, ExecutionError> {
        let name = &site.function.name;
        let block = site.block;
        let span = site.span;
        let depth = site.depth;
        let numeric_type = result_type.numeric_type();
        let numeric_error =
            |error: NumericRuntimeError| Self::error(name, Some(block), span, error.to_string());
        match operation {
            MirOperation::Integer(value) => {
                let ty = numeric_type.ok_or_else(|| {
                    Self::error(
                        name,
                        Some(block),
                        span,
                        "integer literal has non-numeric type",
                    )
                })?;
                Ok(RuntimeValue::Numeric(
                    NumericValue::integer(ty, BigInt::from(*value)).map_err(numeric_error)?,
                ))
            }
            MirOperation::Natural(value) => {
                let ty = numeric_type.ok_or_else(|| {
                    Self::error(
                        name,
                        Some(block),
                        span,
                        "Natural literal has non-numeric type",
                    )
                })?;
                Ok(RuntimeValue::Numeric(
                    NumericValue::integer(ty, BigInt::from(*value)).map_err(numeric_error)?,
                ))
            }
            MirOperation::BigInteger(value) => {
                if big_integer_literal_bit_bound(value) > self.limits.max_numeric_bits {
                    return Err(Self::error(
                        name,
                        Some(block),
                        span,
                        "BigInt literal exceeds configured bit budget",
                    ));
                }
                Ok(RuntimeValue::Numeric(NumericValue::BigInt(
                    parse_big_integer_literal(value).map_err(numeric_error)?,
                )))
            }
            MirOperation::Decimal { ty, value } => {
                if big_integer_literal_bit_bound(value) > self.limits.max_numeric_bits {
                    return Err(Self::error(
                        name,
                        Some(block),
                        span,
                        "Decimal literal exceeds configured numeric budget",
                    ));
                }
                let format = decimal_format(*ty).ok_or_else(|| {
                    Self::error(name, Some(block), span, "invalid Decimal MIR type")
                })?;
                let context = match format {
                    DecimalFormat::Decimal32 => DecimalContext::decimal32(),
                    DecimalFormat::Decimal64 => DecimalContext::decimal64(),
                };
                let parsed = DecimalValue::parse(value, context).map_err(numeric_error)?;
                self.record_decimal_status(parsed.status);
                Ok(RuntimeValue::Numeric(NumericValue::Decimal {
                    format,
                    value: parsed.value,
                }))
            }
            MirOperation::Quantized {
                ty,
                raw,
                scale,
                zero_point,
            } => {
                let dtype = QuantizedDType::from_numeric_type(*ty).ok_or_else(|| {
                    Self::error(name, Some(block), span, "invalid quantized MIR type")
                })?;
                let raw = numeric_i64(&Self::lookup(values, *raw, name, block, span)?)
                    .and_then(|value| i16::try_from(value).ok())
                    .ok_or_else(|| {
                        Self::error(name, Some(block), span, "quantized raw value is not i16")
                    })?;
                let scale = numeric_f64(&Self::lookup(values, *scale, name, block, span)?)
                    .map(|value| value as f32)
                    .ok_or_else(|| {
                        Self::error(name, Some(block), span, "quantized scale is not numeric")
                    })?;
                let zero_point =
                    numeric_i64(&Self::lookup(values, *zero_point, name, block, span)?)
                        .and_then(|value| i16::try_from(value).ok())
                        .ok_or_else(|| {
                            Self::error(name, Some(block), span, "quantized zero-point is not i16")
                        })?;
                let value = Quantized::new(dtype, raw, scale, zero_point).map_err(numeric_error)?;
                Ok(RuntimeValue::Numeric(NumericValue::Quantized(value)))
            }
            MirOperation::Float32(bits) => Ok(RuntimeValue::Numeric(NumericValue::Float(
                BinaryFloat::F32(*bits),
            ))),
            MirOperation::Float64(bits) => Ok(RuntimeValue::Numeric(NumericValue::Float(
                BinaryFloat::F64(*bits),
            ))),
            MirOperation::Boolean(value) => Ok(RuntimeValue::Boolean(*value)),
            MirOperation::Text(value) => Ok(RuntimeValue::Text(value.clone())),
            MirOperation::Copy(id) => Self::lookup(values, *id, name, block, span),
            MirOperation::NumericCast {
                operand,
                from,
                to,
                kind,
                contract,
                ..
            } => {
                let value = Self::lookup(values, *operand, name, block, span)?;
                let valid_source = match (&value, from.numeric_type()) {
                    (RuntimeValue::Numeric(value), Some(expected)) => {
                        value.numeric_type() == expected
                    }
                    _ => false,
                };
                if !valid_source
                    || *kind == crate::numeric::ConversionKind::Unsupported
                    || to.numeric_type().is_none()
                {
                    return Err(Self::error(
                        name,
                        Some(block),
                        span,
                        "numeric cast operand does not match its verified source type",
                    ));
                }
                self.eval_unary_with_status(value, "cast", *to, Some(*contract))
                    .map_err(numeric_error)
            }
            MirOperation::Unary {
                operator,
                operand,
                contract,
                ..
            } => {
                let operand = Self::lookup(values, *operand, name, block, span)?;
                self.eval_unary_with_status(operand, operator, result_type, *contract)
                    .map_err(numeric_error)
            }
            MirOperation::Binary {
                operator,
                left,
                right,
                contract,
                ..
            } => {
                let left = Self::lookup(values, *left, name, block, span)?;
                let right = Self::lookup(values, *right, name, block, span)?;
                self.eval_binary(left, right, operator, result_type, *contract)
                    .map_err(numeric_error)
            }
            MirOperation::Call {
                function: callee,
                arguments,
                ..
            } => {
                let arguments = lookup_values(values, arguments)
                    .map_err(|message| Self::error(name, Some(block), span, message))?;
                self.execute_function(callee, arguments, depth + 1)
            }
        }
    }

    fn record_decimal_status(&mut self, status: DecimalStatus) {
        self.decimal_status.invalid |= status.invalid;
        self.decimal_status.division_by_zero |= status.division_by_zero;
        self.decimal_status.overflow |= status.overflow;
        self.decimal_status.underflow |= status.underflow;
        self.decimal_status.inexact |= status.inexact;
        self.decimal_status.rounded |= status.rounded;
        self.decimal_status.subnormal |= status.subnormal;
    }

    fn record_float_status(&mut self, status: FloatStatus) {
        self.float_status.merge(status);
    }

    fn eval_unary_with_status(
        &mut self,
        operand: RuntimeValue,
        operator: &str,
        result_type: MirType,
        numeric_contract: Option<NumericContract>,
    ) -> Result<RuntimeValue, NumericRuntimeError> {
        if operator == "cast"
            && let Some(target) = result_type.numeric_type()
            && target.is_float()
            && let RuntimeValue::Numeric(source) = &operand
            && source.is_finite()
        {
            let exact = source.convert_to(
                NumericType::Rational,
                RoundingMode::TiesToEven,
                OverflowMode::Checked,
            )?;
            let contract = numeric_contract.ok_or(NumericRuntimeError::InvalidContract)?;
            let converted = convert_numeric_with_policy(
                source.clone(),
                target,
                contract.rounding,
                contract.overflow,
                contract.decimal_precision,
                contract.trap_fp_exceptions,
            )?;
            let mut status = FloatStatus::default();
            if let NumericValue::Float(value) = &converted {
                if value.to_f64().is_infinite() {
                    status.overflow = true;
                    status.inexact = true;
                    status.rounded = true;
                } else if let Ok(actual) = converted.convert_to(
                    NumericType::Rational,
                    RoundingMode::TiesToEven,
                    OverflowMode::Checked,
                ) {
                    status.inexact = exact != actual;
                    status.rounded = status.inexact;
                }
                let min_normal = match value.format() {
                    crate::numeric_runtime::float::FloatFormat::F16 => 2.0_f64.powi(-14),
                    crate::numeric_runtime::float::FloatFormat::BF16
                    | crate::numeric_runtime::float::FloatFormat::F32 => 2.0_f64.powi(-126),
                    crate::numeric_runtime::float::FloatFormat::F64 => 2.0_f64.powi(-1022),
                };
                status.subnormal = value.to_f64() != 0.0 && value.to_f64().abs() < min_normal;
                status.underflow = (value.to_f64() == 0.0 || status.subnormal) && status.inexact;
            }
            if numeric_contract.is_some_and(|contract| contract.trap_fp_exceptions) && status.any()
            {
                return Err(NumericRuntimeError::FloatingPointException);
            }
            self.record_float_status(status);
        }
        if operator == "cast"
            && let Some(target) = result_type.numeric_type()
            && let Some(format) = decimal_format(target)
            && let RuntimeValue::Numeric(source) = &operand
            && source.is_finite()
        {
            let exact = source.convert_to(
                NumericType::Rational,
                RoundingMode::TiesToEven,
                OverflowMode::Checked,
            )?;
            let NumericValue::Rational(exact) = exact else {
                return Err(NumericRuntimeError::UnsupportedOperation);
            };
            let mut context = match format {
                DecimalFormat::Decimal32 => DecimalContext::decimal32(),
                DecimalFormat::Decimal64 => DecimalContext::decimal64(),
            };
            let contract = numeric_contract.ok_or(NumericRuntimeError::InvalidContract)?;
            context.rounding = decimal_rounding(contract.rounding)?;
            context.precision = contract.decimal_precision.unwrap_or(context.precision);
            if contract.trap_fp_exceptions {
                context.traps.inexact = true;
                context.traps.underflow = true;
            }
            let converted =
                DecimalValue::from_ratio(exact.numerator(), exact.denominator(), context)?;
            self.record_decimal_status(converted.status);
        }
        let mut result =
            eval_unary_with_contract(operand.clone(), operator, result_type, numeric_contract)?;
        if numeric_contract.is_some_and(|contract| contract.require_finite)
            && matches!(&result, RuntimeValue::Numeric(value) if !value.is_finite())
        {
            return Err(NumericRuntimeError::NonFinite);
        }
        if let Some(contract) = numeric_contract
            && (contract.quantized_output_scale.is_some()
                || contract.quantized_output_zero_point.is_some())
        {
            let RuntimeValue::Numeric(NumericValue::Quantized(value)) = &result else {
                return Err(NumericRuntimeError::InvalidContract);
            };
            let scale = contract
                .quantized_output_scale
                .map_or_else(|| value.scale(), |scale| scale.value());
            let zero_point = contract
                .quantized_output_zero_point
                .unwrap_or_else(|| value.zero_point());
            let quantized = NumericValue::Quantized(*value).quantize_to(
                contract.result_type,
                scale,
                zero_point,
                contract.rounding,
            )?;
            if quantized.saturated && contract.overflow != OverflowMode::Saturating {
                return Err(NumericRuntimeError::Overflow);
            }
            result = RuntimeValue::Numeric(NumericValue::Quantized(quantized.value));
        }
        if let Some(contract) = numeric_contract
            && let Some(range) = contract.integer_range
        {
            if operator != "cast"
                && let RuntimeValue::Numeric(input) = &operand
                && input.numeric_type() == contract.value_type
                && !integer_value_in_range(input, contract.value_type, range)
            {
                return Err(NumericRuntimeError::InvalidContract);
            }
            if let RuntimeValue::Numeric(output) = &result
                && output.numeric_type() == contract.value_type
                && !integer_value_in_range(output, contract.value_type, range)
            {
                return Err(NumericRuntimeError::InvalidContract);
            }
        }
        if let Some(contract) = numeric_contract
            && (contract.absolute_error.is_some() || contract.relative_error.is_some())
            && let (RuntimeValue::Numeric(input), RuntimeValue::Numeric(output)) =
                (&operand, &result)
        {
            input.enforce_unary_error_bounds(output, operator, contract)?;
        }
        if matches!(
            operator,
            "exp" | "ln" | "sqrt" | "sin" | "cos" | "tan" | "sinh" | "cosh" | "tanh"
        ) {
            match (&operand, &result) {
                (
                    RuntimeValue::Numeric(NumericValue::Float(input)),
                    RuntimeValue::Numeric(NumericValue::Float(output)),
                ) => {
                    let status = float_unary_status(*input, *output, operator);
                    if numeric_contract.is_some_and(|contract| {
                        contract.overflow == OverflowMode::Trap && status.overflow
                    }) {
                        return Err(NumericRuntimeError::Overflow);
                    }
                    if numeric_contract.is_some_and(|contract| contract.trap_fp_exceptions)
                        && status.any()
                    {
                        return Err(NumericRuntimeError::FloatingPointException);
                    }
                    self.record_float_status(status);
                }
                (
                    RuntimeValue::Numeric(NumericValue::Complex64(input)),
                    RuntimeValue::Numeric(NumericValue::Complex64(output)),
                ) => {
                    let status = complex_unary_status(
                        f64::from(input.re),
                        f64::from(input.im),
                        f64::from(output.re),
                        f64::from(output.im),
                        f64::from(f32::MIN_POSITIVE),
                        operator,
                    );
                    if numeric_contract.is_some_and(|contract| {
                        contract.overflow == OverflowMode::Trap && status.overflow
                    }) {
                        return Err(NumericRuntimeError::Overflow);
                    }
                    if numeric_contract.is_some_and(|contract| contract.trap_fp_exceptions)
                        && status.any()
                    {
                        return Err(NumericRuntimeError::FloatingPointException);
                    }
                    self.record_float_status(status);
                }
                (
                    RuntimeValue::Numeric(NumericValue::Complex128(input)),
                    RuntimeValue::Numeric(NumericValue::Complex128(output)),
                ) => {
                    let status = complex_unary_status(
                        input.re,
                        input.im,
                        output.re,
                        output.im,
                        f64::MIN_POSITIVE,
                        operator,
                    );
                    if numeric_contract.is_some_and(|contract| {
                        contract.overflow == OverflowMode::Trap && status.overflow
                    }) {
                        return Err(NumericRuntimeError::Overflow);
                    }
                    if numeric_contract.is_some_and(|contract| contract.trap_fp_exceptions)
                        && status.any()
                    {
                        return Err(NumericRuntimeError::FloatingPointException);
                    }
                    self.record_float_status(status);
                }
                _ => {}
            }
        }
        if operator == "abs" {
            let status = match (&operand, &result) {
                (
                    RuntimeValue::Numeric(NumericValue::Complex64(input)),
                    RuntimeValue::Numeric(NumericValue::Float(output)),
                ) => complex_abs_status(
                    f64::from(input.re),
                    f64::from(input.im),
                    *output,
                    f64::from(f32::MIN_POSITIVE),
                ),
                (
                    RuntimeValue::Numeric(NumericValue::Complex128(input)),
                    RuntimeValue::Numeric(NumericValue::Float(output)),
                ) => complex_abs_status(input.re, input.im, *output, f64::MIN_POSITIVE),
                _ => FloatStatus::default(),
            };
            if numeric_contract
                .is_some_and(|contract| contract.overflow == OverflowMode::Trap && status.overflow)
            {
                return Err(NumericRuntimeError::Overflow);
            }
            if numeric_contract.is_some_and(|contract| contract.trap_fp_exceptions) && status.any()
            {
                return Err(NumericRuntimeError::FloatingPointException);
            }
            self.record_float_status(status);
        }
        Ok(result)
    }

    fn check_numeric_growth_budget(
        &self,
        left: &RuntimeValue,
        right: &RuntimeValue,
        operator: &str,
        result_type: MirType,
    ) -> Result<(), NumericRuntimeError> {
        let (RuntimeValue::Numeric(left), RuntimeValue::Numeric(right)) = (left, right) else {
            return Ok(());
        };
        let left_type = left.numeric_type();
        let right_type = right.numeric_type();
        let target = result_type.numeric_type().unwrap_or(left_type);
        if !matches!(target, NumericType::BigInt | NumericType::Rational)
            || !(left_type.is_integer() || left_type == NumericType::Rational)
            || !(right_type.is_integer() || right_type == NumericType::Rational)
        {
            return Ok(());
        }

        let left_bits = left.estimated_bits().max(1);
        let right_bits = right.estimated_bits().max(1);
        let is_zero = |value: &NumericValue| match value {
            NumericValue::Integer { value, .. } => value.to_i64() == Some(0),
            NumericValue::BigInt(value) => value.as_inner().to_i64() == Some(0),
            NumericValue::Rational(value) => value.numerator().to_i64() == Some(0),
            _ => false,
        };
        let is_unit = |value: &NumericValue| match value {
            NumericValue::Integer { value, .. } => {
                matches!(value.to_i64(), Some(-1 | 1))
            }
            NumericValue::BigInt(value) => {
                matches!(value.as_inner().to_i64(), Some(-1 | 1))
            }
            NumericValue::Rational(value) => {
                matches!(value.numerator().to_i64(), Some(-1 | 1))
                    && value.denominator().to_i64() == Some(1)
            }
            _ => false,
        };
        let left_zero = is_zero(left);
        let right_zero = is_zero(right);
        let left_unit = is_unit(left);
        let right_unit = is_unit(right);

        let bound = if target == NumericType::BigInt {
            match operator {
                "+" | "-" if left_zero => right_bits,
                "+" | "-" if right_zero => left_bits,
                "+" | "-" => left_bits.max(right_bits).saturating_add(1),
                "*" if left_zero || right_zero => 1,
                "*" if left_unit => right_bits,
                "*" if right_unit => left_bits,
                "*" => left_bits.saturating_add(right_bits),
                "<<" if left_zero => 1,
                "<<" => {
                    let shift = numeric_i64(&RuntimeValue::Numeric(right.clone()))
                        .filter(|value| *value >= 0)
                        .ok_or(NumericRuntimeError::InvalidPrecision)?
                        as u64;
                    left_bits.saturating_add(shift)
                }
                "**" if left_zero || left_unit => 1,
                "**" => {
                    let exponent = numeric_i64(&RuntimeValue::Numeric(right.clone()))
                        .ok_or(NumericRuntimeError::InvalidPrecision)?;
                    left_bits.saturating_mul(exponent.unsigned_abs().max(1))
                }
                _ => left_bits,
            }
        } else {
            let rational_parts = |value: &NumericValue| match value {
                NumericValue::Integer { value, .. } => Some((value.bits().max(1), 1_u64)),
                NumericValue::BigInt(value) => Some((value.as_inner().bits().max(1), 1_u64)),
                NumericValue::Rational(value) => Some((
                    value.numerator().bits().max(1),
                    value.denominator().bits().max(1),
                )),
                _ => None,
            };
            let (left_num, left_den) =
                rational_parts(left).ok_or(NumericRuntimeError::UnsupportedOperation)?;
            let (right_num, right_den) =
                rational_parts(right).ok_or(NumericRuntimeError::UnsupportedOperation)?;
            match operator {
                "+" | "-" if left_zero => right_bits,
                "+" | "-" if right_zero => left_bits,
                "+" | "-" => left_num
                    .saturating_add(right_den)
                    .max(right_num.saturating_add(left_den))
                    .saturating_add(1)
                    .saturating_add(left_den)
                    .saturating_add(right_den),
                "*" if left_zero || right_zero => 1,
                "*" if left_unit => right_bits,
                "*" if right_unit => left_bits,
                "*" => left_num
                    .saturating_add(right_num)
                    .saturating_add(left_den)
                    .saturating_add(right_den),
                "/" if left_zero || right_zero || right_unit => left_bits,
                "/" => left_num
                    .saturating_add(right_den)
                    .saturating_add(left_den)
                    .saturating_add(right_num),
                "%" | "%%" if left_zero || right_zero || right_unit => 1,
                "%" | "%%" => left_bits
                    .saturating_add(right_bits)
                    .saturating_mul(2)
                    .saturating_add(2),
                "**" if left_zero || left_unit => 1,
                "**" => {
                    let exponent = numeric_i64(&RuntimeValue::Numeric(right.clone()))
                        .ok_or(NumericRuntimeError::InvalidPrecision)?;
                    left_num
                        .saturating_add(left_den)
                        .saturating_mul(exponent.unsigned_abs().max(1))
                }
                "//" if left_zero || right_zero || right_unit => left_bits,
                "//" => left_num
                    .saturating_add(right_den)
                    .max(left_den.saturating_add(right_num))
                    .saturating_add(1),
                _ => left_bits.saturating_add(right_bits),
            }
        };
        if bound > self.limits.max_numeric_bits {
            return Err(NumericRuntimeError::NumericBitBudgetExceeded);
        }
        Ok(())
    }

    fn eval_binary(
        &mut self,
        left: RuntimeValue,
        right: RuntimeValue,
        operator: &str,
        result_type: MirType,
        numeric_contract: Option<NumericContract>,
    ) -> Result<RuntimeValue, NumericRuntimeError> {
        self.check_numeric_growth_budget(&left, &right, operator, result_type)?;
        if let Some(target) = result_type.numeric_type()
            && (target.is_float() || target.is_complex())
            && let Some(numeric_operator) = NumericOperator::from_source(operator)
            && let (RuntimeValue::Numeric(left), RuntimeValue::Numeric(right)) = (&left, &right)
        {
            let contract = numeric_contract.ok_or(NumericRuntimeError::InvalidContract)?;
            let converted_left = convert_numeric_with_policy(
                left.clone(),
                target,
                contract.rounding,
                contract.overflow,
                contract.decimal_precision,
                contract.trap_fp_exceptions,
            )?;
            let converted_right = convert_numeric_with_policy(
                right.clone(),
                target,
                contract.rounding,
                contract.overflow,
                contract.decimal_precision,
                contract.trap_fp_exceptions,
            )?;
            let mut status = FloatStatus::default();
            if target.is_float() {
                for (source, converted) in [(left, &converted_left), (right, &converted_right)] {
                    if source.is_finite() {
                        let exact = source.convert_to(
                            NumericType::Rational,
                            RoundingMode::TiesToEven,
                            OverflowMode::Checked,
                        );
                        let rounded = converted.convert_to(
                            NumericType::Rational,
                            RoundingMode::TiesToEven,
                            OverflowMode::Checked,
                        );
                        match (exact, rounded) {
                            (Ok(exact), Ok(rounded)) if exact != rounded => {
                                status.inexact = true;
                                status.rounded = true;
                            }
                            (Ok(_), Err(_)) if !converted.is_finite() => {
                                status.overflow = true;
                                status.inexact = true;
                                status.rounded = true;
                            }
                            (Err(_), _) => status.uncertain = true,
                            _ => {}
                        }
                    }
                }
            }
            let (result, operation_status) =
                converted_left.binary_with_status(&converted_right, numeric_operator, contract)?;
            status.merge(operation_status);
            self.record_float_status(status);
            return Ok(RuntimeValue::Numeric(result));
        }

        if let Some(target) = result_type.numeric_type()
            && matches!(target, NumericType::Decimal32 | NumericType::Decimal64)
            && let (RuntimeValue::Numeric(left), RuntimeValue::Numeric(right)) = (&left, &right)
        {
            let contract = numeric_contract.ok_or(NumericRuntimeError::InvalidContract)?;
            let left = convert_numeric_with_policy(
                left.clone(),
                target,
                contract.rounding,
                contract.overflow,
                contract.decimal_precision,
                contract.trap_fp_exceptions,
            )?;
            let right = convert_numeric_with_policy(
                right.clone(),
                target,
                contract.rounding,
                contract.overflow,
                contract.decimal_precision,
                contract.trap_fp_exceptions,
            )?;
            if let (
                NumericValue::Decimal {
                    format,
                    value: decimal_left,
                },
                NumericValue::Decimal {
                    format: rhs_format,
                    value: decimal_right,
                },
            ) = (&left, &right)
            {
                if format != rhs_format {
                    return Err(NumericRuntimeError::UnsupportedOperation);
                }
                let mut context = match format {
                    DecimalFormat::Decimal32 => DecimalContext::decimal32(),
                    DecimalFormat::Decimal64 => DecimalContext::decimal64(),
                };
                context.rounding = decimal_rounding(contract.rounding)?;
                context.precision = contract.decimal_precision.unwrap_or(context.precision);
                if contract.trap_fp_exceptions {
                    context.traps.inexact = true;
                    context.traps.underflow = true;
                }
                let operation = if operator == "%%" {
                    NumericOperator::EuclideanRemainder
                } else {
                    NumericOperator::from_source(operator)
                        .ok_or(NumericRuntimeError::UnsupportedOperation)?
                };
                let status_result = match operation {
                    NumericOperator::Add => decimal_left.checked_add(decimal_right, context)?,
                    NumericOperator::Subtract => {
                        decimal_left.checked_sub(decimal_right, context)?
                    }
                    NumericOperator::Multiply => {
                        decimal_left.checked_mul(decimal_right, context)?
                    }
                    NumericOperator::Divide => decimal_left.checked_div(decimal_right, context)?,
                    NumericOperator::FloorDivide => {
                        decimal_left.checked_floor_div(decimal_right, context)?
                    }
                    NumericOperator::Remainder => {
                        decimal_left.checked_rem(decimal_right, context)?
                    }
                    NumericOperator::EuclideanRemainder => {
                        decimal_left.checked_euclidean_rem(decimal_right, context)?
                    }
                    NumericOperator::Power => {
                        decimal_left.checked_pow(decimal_right.to_i32_exact()?, context)?
                    }
                    _ => return Err(NumericRuntimeError::UnsupportedOperation),
                };
                self.record_decimal_status(status_result.status);
                return Ok(RuntimeValue::Numeric(
                    left.binary(&right, operation, contract)?,
                ));
            }
        }
        let result = eval_binary_value(left, right, operator, result_type, numeric_contract)?;
        if numeric_contract.is_some_and(|contract| contract.require_finite)
            && matches!(&result, RuntimeValue::Numeric(value) if !value.is_finite())
        {
            return Err(NumericRuntimeError::NonFinite);
        }
        Ok(result)
    }

    fn eval_contract(
        &mut self,
        function: &MirFunction,
        expression: &MirContractExpr,
        arguments: &[RuntimeValue],
        result: Option<&RuntimeValue>,
        depth: usize,
    ) -> Result<RuntimeValue, ExecutionError> {
        let name = &function.name;
        let span = expression.span;
        self.tick(name, function.entry, span)?;
        let numeric_error =
            |error: NumericRuntimeError| Self::error(name, None, span, error.to_string());
        let evaluated = match &expression.kind {
            MirContractExprKind::Integer(value) => {
                let ty = expression.ty.numeric_type().ok_or_else(|| {
                    Self::error(name, None, span, "contract integer has non-numeric type")
                })?;
                Ok(RuntimeValue::Numeric(
                    NumericValue::integer(ty, BigInt::from(*value)).map_err(numeric_error)?,
                ))
            }
            MirContractExprKind::Natural(value) => {
                let ty = expression.ty.numeric_type().ok_or_else(|| {
                    Self::error(name, None, span, "contract Natural has non-numeric type")
                })?;
                Ok(RuntimeValue::Numeric(
                    NumericValue::integer(ty, BigInt::from(*value)).map_err(numeric_error)?,
                ))
            }
            MirContractExprKind::BigInteger(value) => {
                if (value.len() as u64).saturating_mul(4) > self.limits.max_numeric_bits {
                    return Err(Self::error(
                        name,
                        None,
                        span,
                        "BigInt contract literal exceeds configured bit budget",
                    ));
                }
                Ok(RuntimeValue::Numeric(NumericValue::BigInt(
                    parse_big_integer_literal(value).map_err(numeric_error)?,
                )))
            }
            MirContractExprKind::Decimal { ty, value } => {
                if (value.len() as u64).saturating_mul(4) > self.limits.max_numeric_bits {
                    return Err(Self::error(
                        name,
                        None,
                        span,
                        "Decimal contract literal exceeds configured numeric budget",
                    ));
                }
                let format = decimal_format(*ty).ok_or_else(|| {
                    Self::error(name, None, span, "invalid Decimal contract type")
                })?;
                let context = match format {
                    DecimalFormat::Decimal32 => DecimalContext::decimal32(),
                    DecimalFormat::Decimal64 => DecimalContext::decimal64(),
                };
                let parsed = DecimalValue::parse(value, context).map_err(numeric_error)?;
                self.record_decimal_status(parsed.status);
                Ok(RuntimeValue::Numeric(NumericValue::Decimal {
                    format,
                    value: parsed.value,
                }))
            }
            MirContractExprKind::Float32(bits) => Ok(RuntimeValue::Numeric(NumericValue::Float(
                BinaryFloat::F32(*bits),
            ))),
            MirContractExprKind::Float64(bits) => Ok(RuntimeValue::Numeric(NumericValue::Float(
                BinaryFloat::F64(*bits),
            ))),
            MirContractExprKind::Boolean(value) => Ok(RuntimeValue::Boolean(*value)),
            MirContractExprKind::Text(value) => Ok(RuntimeValue::Text(value.clone())),
            MirContractExprKind::Parameter(index) => {
                arguments.get(*index).cloned().ok_or_else(|| {
                    Self::error(name, None, span, "contract parameter index out of bounds")
                })
            }
            MirContractExprKind::Result => result.cloned().ok_or_else(|| {
                Self::error(name, None, span, "result is unavailable in this contract")
            }),
            MirContractExprKind::Unary { operator, operand } => {
                let operand = self.eval_contract(function, operand, arguments, result, depth)?;
                self.eval_unary_with_status(operand, operator, expression.ty, None)
                    .map_err(numeric_error)
            }
            MirContractExprKind::Binary {
                left,
                operator,
                right,
            } => {
                let left = self.eval_contract(function, left, arguments, result, depth)?;
                let right = self.eval_contract(function, right, arguments, result, depth)?;
                let numeric_contract = expression.ty.numeric_type().map(NumericContract::checked);
                self.eval_binary(left, right, operator, expression.ty, numeric_contract)
                    .map_err(numeric_error)
            }
            MirContractExprKind::Call {
                function: callee,
                arguments: call_args,
            } => {
                let call_args = call_args
                    .iter()
                    .map(|argument| {
                        self.eval_contract(function, argument, arguments, result, depth)
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                self.execute_function(callee, call_args, depth + 1)
            }
        };
        if let Ok(RuntimeValue::Numeric(value)) = &evaluated
            && value.estimated_bits() > self.limits.max_numeric_bits
        {
            return Err(Self::error(
                name,
                None,
                span,
                "numeric contract value exceeds configured bit budget",
            ));
        }
        evaluated
    }
}

fn lookup_values(
    values: &HashMap<ValueId, RuntimeValue>,
    ids: &[ValueId],
) -> Result<Vec<RuntimeValue>, String> {
    ids.iter()
        .map(|id| {
            values
                .get(id)
                .cloned()
                .ok_or_else(|| format!("SSA value {} is undefined", id.0))
        })
        .collect()
}

fn big_integer_literal_parts(value: &str) -> (u32, &str) {
    if let Some(digits) = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
    {
        (16, digits)
    } else if let Some(digits) = value
        .strip_prefix("0b")
        .or_else(|| value.strip_prefix("0B"))
    {
        (2, digits)
    } else if let Some(digits) = value
        .strip_prefix("0o")
        .or_else(|| value.strip_prefix("0O"))
    {
        (8, digits)
    } else {
        (10, value)
    }
}

fn big_integer_literal_bit_bound(value: &str) -> u64 {
    let (radix, digits) = big_integer_literal_parts(value);
    let digit_count = digits.bytes().filter(|byte| *byte != b'_').count() as u64;
    match radix {
        2 => digit_count,
        8 => digit_count.saturating_mul(3),
        16 => digit_count.saturating_mul(4),
        _ => digit_count.saturating_mul(3_322).saturating_add(999) / 1_000,
    }
}

fn parse_big_integer_literal(value: &str) -> Result<BigInteger, NumericRuntimeError> {
    let (radix, digits) = big_integer_literal_parts(value);
    BigInteger::parse(digits, radix)
}

fn decimal_format(ty: NumericType) -> Option<DecimalFormat> {
    match ty {
        NumericType::Decimal32 => Some(DecimalFormat::Decimal32),
        NumericType::Decimal64 => Some(DecimalFormat::Decimal64),
        _ => None,
    }
}

fn value_matches_type(value: &RuntimeValue, ty: MirType) -> bool {
    match (value, ty) {
        (RuntimeValue::Unit, MirType::Unit)
        | (RuntimeValue::Boolean(_), MirType::Bool)
        | (RuntimeValue::Text(_), MirType::Text) => true,
        (RuntimeValue::Numeric(value), MirType::Integer { .. } | MirType::Numeric(_)) => {
            ty.numeric_type() == Some(value.numeric_type())
        }
        _ => false,
    }
}

fn numeric_value(value: RuntimeValue) -> Result<NumericValue, NumericRuntimeError> {
    match value {
        RuntimeValue::Numeric(value) => Ok(value),
        _ => Err(NumericRuntimeError::UnsupportedOperation),
    }
}

fn numeric_i64(value: &RuntimeValue) -> Option<i64> {
    let RuntimeValue::Numeric(value) = value else {
        return None;
    };
    let converted = value
        .convert_to(
            NumericType::I64,
            RoundingMode::TiesToEven,
            OverflowMode::Checked,
        )
        .ok()?;
    match converted {
        NumericValue::Integer { value, .. } => value.to_i64(),
        _ => None,
    }
}

fn numeric_f64(value: &RuntimeValue) -> Option<f64> {
    let RuntimeValue::Numeric(value) = value else {
        return None;
    };
    let converted = value
        .convert_to(
            NumericType::F64,
            RoundingMode::TiesToEven,
            OverflowMode::Checked,
        )
        .ok()?;
    match converted {
        NumericValue::Float(value) => Some(value.to_f64()),
        _ => None,
    }
}

fn convert_numeric(
    value: NumericValue,
    target: NumericType,
) -> Result<NumericValue, NumericRuntimeError> {
    value.convert_to(target, RoundingMode::TiesToEven, OverflowMode::Checked)
}

fn convert_numeric_with_policy(
    value: NumericValue,
    target: NumericType,
    rounding: RoundingMode,
    overflow: OverflowMode,
    decimal_precision: Option<u32>,
    trap_fp_exceptions: bool,
) -> Result<NumericValue, NumericRuntimeError> {
    if let Some(precision) = decimal_precision
        && matches!(target, NumericType::Decimal32 | NumericType::Decimal64)
        && value.is_finite()
    {
        let exact = value.convert_to(
            NumericType::Rational,
            RoundingMode::TiesToEven,
            OverflowMode::Checked,
        )?;
        let NumericValue::Rational(exact) = exact else {
            return Err(NumericRuntimeError::UnsupportedOperation);
        };
        let format = if target == NumericType::Decimal32 {
            DecimalFormat::Decimal32
        } else {
            DecimalFormat::Decimal64
        };
        let mut context = match format {
            DecimalFormat::Decimal32 => DecimalContext::decimal32(),
            DecimalFormat::Decimal64 => DecimalContext::decimal64(),
        };
        context.rounding = decimal_rounding(rounding)?;
        context.precision = precision;
        if trap_fp_exceptions {
            context.traps.inexact = true;
            context.traps.underflow = true;
        }
        let converted = DecimalValue::from_ratio(exact.numerator(), exact.denominator(), context)?;
        return Ok(NumericValue::Decimal {
            format,
            value: converted.value,
        });
    }
    value.convert_to(target, rounding, overflow)
}

#[cfg(test)]
fn eval_unary(
    operand: RuntimeValue,
    operator: &str,
    result_type: MirType,
) -> Result<RuntimeValue, NumericRuntimeError> {
    let contract = result_type.numeric_type().map(NumericContract::checked);
    eval_unary_with_contract(operand, operator, result_type, contract)
}

fn eval_unary_with_contract(
    operand: RuntimeValue,
    operator: &str,
    result_type: MirType,
    numeric_contract: Option<NumericContract>,
) -> Result<RuntimeValue, NumericRuntimeError> {
    match operator {
        "!" => match operand {
            RuntimeValue::Boolean(value) => Ok(RuntimeValue::Boolean(!value)),
            _ => Err(NumericRuntimeError::UnsupportedOperation),
        },
        "finito" => match operand {
            RuntimeValue::Numeric(value) => Ok(RuntimeValue::Boolean(value.is_finite())),
            _ => Err(NumericRuntimeError::UnsupportedOperation),
        },
        "-" => {
            let value = numeric_value(operand)?;
            let contract = numeric_contract.ok_or(NumericRuntimeError::InvalidContract)?;
            let overflow = contract.overflow;
            Ok(RuntimeValue::Numeric(value.negate(overflow)?))
        }
        "abs" => {
            let value = numeric_value(operand)?;
            let contract = numeric_contract.ok_or(NumericRuntimeError::InvalidContract)?;
            Ok(RuntimeValue::Numeric(
                value.abs(contract.overflow, contract.rounding)?,
            ))
        }
        "conjugado" | "conj" => {
            let value = numeric_value(operand)?;
            let contract = numeric_contract.ok_or(NumericRuntimeError::InvalidContract)?;
            if value.numeric_type() != contract.value_type {
                return Err(NumericRuntimeError::InvalidContract);
            }
            Ok(RuntimeValue::Numeric(numeric_transcendental(
                value, operator,
            )?))
        }
        "exp" | "ln" | "sqrt" | "sin" | "cos" | "tan" | "sinh" | "cosh" | "tanh" => {
            let value = numeric_value(operand)?;
            let contract = numeric_contract.ok_or(NumericRuntimeError::InvalidContract)?;
            if value.numeric_type() != contract.value_type {
                return Err(NumericRuntimeError::InvalidContract);
            }
            if matches!(value, NumericValue::Float(_))
                && contract.rounding != RoundingMode::TiesToEven
            {
                return Err(NumericRuntimeError::UnsupportedOperation);
            }
            let working_value = if contract.accumulation_type == contract.value_type {
                value
            } else {
                convert_numeric_with_policy(
                    value,
                    contract.accumulation_type,
                    contract.rounding,
                    contract.overflow,
                    contract.decimal_precision,
                    contract.trap_fp_exceptions,
                )?
            };
            let result = numeric_transcendental(working_value, operator)?;
            let result = if contract.result_type == contract.accumulation_type {
                result
            } else {
                convert_numeric_with_policy(
                    result,
                    contract.result_type,
                    contract.rounding,
                    contract.overflow,
                    contract.decimal_precision,
                    contract.trap_fp_exceptions,
                )?
            };
            Ok(RuntimeValue::Numeric(result))
        }
        "cast" => {
            let target = result_type
                .numeric_type()
                .ok_or(NumericRuntimeError::UnsupportedOperation)?;
            let contract = numeric_contract.ok_or(NumericRuntimeError::InvalidContract)?;
            Ok(RuntimeValue::Numeric(convert_numeric_with_policy(
                numeric_value(operand)?,
                target,
                contract.rounding,
                contract.overflow,
                contract.decimal_precision,
                contract.trap_fp_exceptions,
            )?))
        }
        _ => Err(NumericRuntimeError::UnsupportedOperation),
    }
}

fn float_unary_status(
    input: crate::numeric_runtime::float::BinaryFloat,
    output: crate::numeric_runtime::float::BinaryFloat,
    operator: &str,
) -> FloatStatus {
    let input_value = input.to_f64();
    let output_value = output.to_f64();
    let mut status = FloatStatus::default();
    if !input_value.is_finite() {
        status.invalid = input_value.is_infinite()
            && output_value.is_nan()
            && matches!(operator, "ln" | "sqrt" | "sin" | "cos" | "tan");
        return status;
    }
    status.invalid = output_value.is_nan();
    status.division_by_zero = operator == "ln" && input_value == 0.0;
    status.overflow = output_value.is_infinite() && !status.division_by_zero && !status.invalid;

    let exact = match operator {
        "exp" => input_value == 0.0,
        "ln" => input_value == 1.0,
        "sin" | "tan" | "sinh" | "tanh" => input_value == 0.0,
        "cos" | "cosh" => input_value == 0.0,
        "sqrt" => {
            if input_value < 0.0 || !input_value.is_finite() {
                false
            } else {
                let input_exact = NumericValue::Float(input).convert_to(
                    NumericType::Rational,
                    RoundingMode::TiesToEven,
                    OverflowMode::Checked,
                );
                let output_exact = NumericValue::Float(output).convert_to(
                    NumericType::Rational,
                    RoundingMode::TiesToEven,
                    OverflowMode::Checked,
                );
                matches!(
                    (input_exact, output_exact),
                    (
                        Ok(NumericValue::Rational(input)),
                        Ok(NumericValue::Rational(output))
                    ) if output.checked_mul(&output) == input
                )
            }
        }
        _ => false,
    };
    status.inexact = !exact && !status.invalid && !status.division_by_zero;
    status.rounded = status.inexact;
    let min_normal = match output.format() {
        crate::numeric_runtime::float::FloatFormat::F16 => 2.0_f64.powi(-14),
        crate::numeric_runtime::float::FloatFormat::BF16
        | crate::numeric_runtime::float::FloatFormat::F32 => 2.0_f64.powi(-126),
        crate::numeric_runtime::float::FloatFormat::F64 => 2.0_f64.powi(-1022),
    };
    status.subnormal =
        output_value != 0.0 && output_value.abs() < min_normal && output_value.is_finite();
    status.underflow =
        (output_value == 0.0 || status.subnormal) && status.inexact && !status.invalid;
    status
}

fn complex_unary_status(
    input_re: f64,
    input_im: f64,
    output_re: f64,
    output_im: f64,
    minimum_normal: f64,
    operator: &str,
) -> FloatStatus {
    let mut status = FloatStatus::default();
    let input_finite = input_re.is_finite() && input_im.is_finite();
    let input_infinite = input_re.is_infinite() || input_im.is_infinite();
    let output_nan = output_re.is_nan() || output_im.is_nan();
    let output_infinite = output_re.is_infinite() || output_im.is_infinite();
    status.invalid = output_nan
        && (input_finite || (input_infinite && matches!(operator, "sin" | "cos" | "tan")));
    status.division_by_zero = operator == "ln" && input_re == 0.0 && input_im == 0.0;
    status.overflow =
        output_infinite && input_finite && !status.invalid && !status.division_by_zero;

    let exact = match operator {
        "exp" => input_re == 0.0 && input_im == 0.0,
        "ln" => input_re == 1.0 && input_im == 0.0,
        "sqrt" => {
            (input_re == 0.0 && input_im == 0.0)
                || (input_im == 0.0
                    && ((input_re >= 0.0 && output_im == 0.0 && output_re * output_re == input_re)
                        || (input_re < 0.0
                            && output_re == 0.0
                            && output_im * output_im == -input_re)))
        }
        "sin" | "tan" | "sinh" | "tanh" => input_re == 0.0 && input_im == 0.0,
        "cos" | "cosh" => input_re == 0.0 && input_im == 0.0,
        _ => false,
    };
    status.inexact = input_finite && !exact && !status.invalid && !status.division_by_zero;
    status.rounded = status.inexact;
    status.subnormal = [output_re, output_im].into_iter().any(|component| {
        component.is_finite() && component != 0.0 && component.abs() < minimum_normal
    });
    let output_zero = output_re == 0.0 && output_im == 0.0;
    status.underflow = (status.subnormal || output_zero) && status.inexact;
    status
}

fn complex_abs_status(
    input_re: f64,
    input_im: f64,
    output: BinaryFloat,
    minimum_normal: f64,
) -> FloatStatus {
    let magnitude = output.to_f64();
    let input_finite = input_re.is_finite() && input_im.is_finite();
    let mut status = FloatStatus {
        invalid: input_finite && magnitude.is_nan(),
        overflow: input_finite && magnitude.is_infinite(),
        ..FloatStatus::default()
    };
    let scale = input_re.abs().max(input_im.abs());
    let exact = if scale == 0.0 {
        magnitude == 0.0
    } else {
        let scaled_re = input_re / scale;
        let scaled_im = input_im / scale;
        let scaled_magnitude = magnitude / scale;
        scaled_magnitude * scaled_magnitude == scaled_re * scaled_re + scaled_im * scaled_im
    };
    status.inexact = input_finite && magnitude.is_finite() && !exact;
    status.rounded = status.inexact;
    status.subnormal =
        magnitude.is_finite() && magnitude != 0.0 && magnitude.abs() < minimum_normal;
    status.underflow = (magnitude == 0.0 || status.subnormal) && status.inexact;
    status
}

fn numeric_transcendental(
    value: NumericValue,
    operator: &str,
) -> Result<NumericValue, NumericRuntimeError> {
    match value {
        NumericValue::Float(value) => {
            let real = value.to_f64();
            let result = match operator {
                "conjugado" | "conj" => real,
                "exp" => real.exp(),
                "ln" => real.ln(),
                "sqrt" => real.sqrt(),
                "sin" => real.sin(),
                "cos" => real.cos(),
                "tan" => real.tan(),
                "sinh" => real.sinh(),
                "cosh" => real.cosh(),
                "tanh" => real.tanh(),
                _ => return Err(NumericRuntimeError::UnsupportedOperation),
            };
            Ok(NumericValue::Float(BinaryFloat::from_f64(
                result,
                value.format(),
            )))
        }
        NumericValue::Complex64(value) => {
            let result = match operator {
                "conjugado" | "conj" => value.conjugate(),
                "exp" => value.exp(),
                "ln" => value.ln(),
                "sqrt" => value.sqrt(),
                "sin" => value.sin(),
                "cos" => value.cos(),
                "tan" => value.tan()?,
                "sinh" => value.sinh(),
                "cosh" => value.cosh(),
                "tanh" => value.tanh()?,
                _ => return Err(NumericRuntimeError::UnsupportedOperation),
            };
            Ok(NumericValue::Complex64(result))
        }
        NumericValue::Interval32(value) => {
            let result = match operator {
                "sqrt" => value.checked_sqrt()?,
                "exp" => value.checked_exp()?,
                "ln" => value.checked_ln()?,
                "sin" => value.checked_sin()?,
                "cos" => value.checked_cos()?,
                _ => return Err(NumericRuntimeError::UnsupportedOperation),
            };
            Ok(NumericValue::Interval32(result))
        }
        NumericValue::Interval64(value) => {
            let result = match operator {
                "sqrt" => value.checked_sqrt()?,
                "exp" => value.checked_exp()?,
                "ln" => value.checked_ln()?,
                "sin" => value.checked_sin()?,
                "cos" => value.checked_cos()?,
                _ => return Err(NumericRuntimeError::UnsupportedOperation),
            };
            Ok(NumericValue::Interval64(result))
        }
        NumericValue::Complex128(value) => {
            let result = match operator {
                "conjugado" | "conj" => value.conjugate(),
                "exp" => value.exp(),
                "ln" => value.ln(),
                "sqrt" => value.sqrt(),
                "sin" => value.sin(),
                "cos" => value.cos(),
                "tan" => value.tan()?,
                "sinh" => value.sinh(),
                "cosh" => value.cosh(),
                "tanh" => value.tanh()?,
                _ => return Err(NumericRuntimeError::UnsupportedOperation),
            };
            Ok(NumericValue::Complex128(result))
        }
        _ => Err(NumericRuntimeError::UnsupportedOperation),
    }
}

fn eval_binary_value(
    left: RuntimeValue,
    right: RuntimeValue,
    operator: &str,
    result_type: MirType,
    numeric_contract: Option<NumericContract>,
) -> Result<RuntimeValue, NumericRuntimeError> {
    match operator {
        "y" | "o" => match (left, right) {
            (RuntimeValue::Boolean(a), RuntimeValue::Boolean(b)) => {
                Ok(RuntimeValue::Boolean(if operator == "y" {
                    a && b
                } else {
                    a || b
                }))
            }
            _ => Err(NumericRuntimeError::UnsupportedOperation),
        },
        "==" | "!=" => {
            let equal = match (&left, &right) {
                (RuntimeValue::Unit, RuntimeValue::Unit) => true,
                (RuntimeValue::Boolean(a), RuntimeValue::Boolean(b)) => a == b,
                (RuntimeValue::Text(a), RuntimeValue::Text(b)) => a == b,
                (RuntimeValue::Numeric(a), RuntimeValue::Numeric(b)) => {
                    let target = a
                        .numeric_type()
                        .promote(b.numeric_type())
                        .map_err(|_| NumericRuntimeError::UnsupportedOperation)?;
                    convert_numeric(a.clone(), target)? == convert_numeric(b.clone(), target)?
                }
                _ => return Err(NumericRuntimeError::UnsupportedOperation),
            };
            Ok(RuntimeValue::Boolean(if operator == "==" {
                equal
            } else {
                !equal
            }))
        }
        "<" | "<=" | ">" | ">=" => {
            let (RuntimeValue::Numeric(left), RuntimeValue::Numeric(right)) = (left, right) else {
                return Err(NumericRuntimeError::UnsupportedOperation);
            };
            let target = left
                .numeric_type()
                .promote(right.numeric_type())
                .map_err(|_| NumericRuntimeError::UnsupportedOperation)?;
            let left = convert_numeric(left, target)?;
            let right = convert_numeric(right, target)?;
            let ordering = left.compare(&right)?;
            let result = match (operator, ordering) {
                (_, None) => false,
                ("<", Some(ordering)) => ordering.is_lt(),
                ("<=", Some(ordering)) => !ordering.is_gt(),
                (">", Some(ordering)) => ordering.is_gt(),
                (">=", Some(ordering)) => !ordering.is_lt(),
                _ => false,
            };
            Ok(RuntimeValue::Boolean(result))
        }
        "rational" => {
            let (RuntimeValue::Numeric(left), RuntimeValue::Numeric(right)) = (left, right) else {
                return Err(NumericRuntimeError::UnsupportedOperation);
            };
            let left = convert_numeric(left, NumericType::BigInt)?;
            let right = convert_numeric(right, NumericType::BigInt)?;
            let (NumericValue::BigInt(left), NumericValue::BigInt(right)) = (left, right) else {
                return Err(NumericRuntimeError::UnsupportedOperation);
            };
            let rational =
                crate::numeric_runtime::Rational::new(left.into_inner(), right.into_inner())?;
            Ok(RuntimeValue::Numeric(NumericValue::Rational(rational)))
        }
        "interval" | "interval_open" | "interval_open_lower" | "interval_open_upper" => {
            let (RuntimeValue::Numeric(left), RuntimeValue::Numeric(right)) = (left, right) else {
                return Err(NumericRuntimeError::UnsupportedOperation);
            };
            let (lower, upper) = (numeric_to_f64(left)?, numeric_to_f64(right)?);
            let (lower_open, upper_open) = match operator {
                "interval_open" => (true, true),
                "interval_open_lower" => (true, false),
                "interval_open_upper" => (false, true),
                _ => (false, false),
            };
            match result_type.numeric_type() {
                Some(NumericType::Interval32) => {
                    Ok(RuntimeValue::Numeric(NumericValue::Interval32(
                        crate::numeric_runtime::interval::Interval32::new_with_bounds(
                            lower as f32,
                            upper as f32,
                            lower_open,
                            upper_open,
                        )?,
                    )))
                }
                Some(NumericType::Interval64) => {
                    Ok(RuntimeValue::Numeric(NumericValue::Interval64(
                        crate::numeric_runtime::interval::Interval64::new_with_bounds(
                            lower, upper, lower_open, upper_open,
                        )?,
                    )))
                }
                _ => Err(NumericRuntimeError::UnsupportedOperation),
            }
        }
        "complex" => {
            let (RuntimeValue::Numeric(left), RuntimeValue::Numeric(right)) = (left, right) else {
                return Err(NumericRuntimeError::UnsupportedOperation);
            };
            let (re, im) = (numeric_to_f64(left)?, numeric_to_f64(right)?);
            match result_type.numeric_type() {
                Some(NumericType::C64) => Ok(RuntimeValue::Numeric(NumericValue::Complex64(
                    Complex64::new(re as f32, im as f32),
                ))),
                Some(NumericType::C128) => Ok(RuntimeValue::Numeric(NumericValue::Complex128(
                    Complex128::new(re, im),
                ))),
                _ => Err(NumericRuntimeError::UnsupportedOperation),
            }
        }
        _ => {
            let operator = NumericOperator::from_source(operator)
                .ok_or(NumericRuntimeError::UnsupportedOperation)?;
            let (left, right) = match (left, right) {
                (RuntimeValue::Numeric(left), RuntimeValue::Numeric(right)) => (left, right),
                (RuntimeValue::Text(mut left), RuntimeValue::Text(right))
                    if operator == NumericOperator::Add =>
                {
                    left.push_str(&right);
                    return Ok(RuntimeValue::Text(left));
                }
                _ => return Err(NumericRuntimeError::UnsupportedOperation),
            };
            let target = result_type
                .numeric_type()
                .ok_or(NumericRuntimeError::UnsupportedOperation)?;
            let contract = numeric_contract.ok_or(NumericRuntimeError::InvalidContract)?;
            let left = convert_numeric_with_policy(
                left,
                target,
                contract.rounding,
                contract.overflow,
                contract.decimal_precision,
                contract.trap_fp_exceptions,
            )?;
            let right = convert_numeric_with_policy(
                right,
                target,
                contract.rounding,
                contract.overflow,
                contract.decimal_precision,
                contract.trap_fp_exceptions,
            )?;
            Ok(RuntimeValue::Numeric(
                left.binary(&right, operator, contract)?,
            ))
        }
    }
}

fn decimal_rounding(rounding: RoundingMode) -> Result<DecimalRounding, NumericRuntimeError> {
    match rounding {
        RoundingMode::TiesToEven => Ok(DecimalRounding::TiesToEven),
        RoundingMode::TiesAway => Ok(DecimalRounding::TiesAway),
        RoundingMode::TowardZero => Ok(DecimalRounding::TowardZero),
        RoundingMode::TowardPositive => Ok(DecimalRounding::TowardPositive),
        RoundingMode::TowardNegative => Ok(DecimalRounding::TowardNegative),
        RoundingMode::Outward => Err(NumericRuntimeError::UnsupportedOperation),
    }
}

fn numeric_to_f64(value: NumericValue) -> Result<f64, NumericRuntimeError> {
    let converted = convert_numeric(value, NumericType::F64)?;
    match converted {
        NumericValue::Float(value) => Ok(value.to_f64()),
        _ => Err(NumericRuntimeError::UnsupportedOperation),
    }
}

/// Executes one named MIR function after structural verification.
pub fn execute(
    program: &MirProgram,
    function: &str,
    arguments: Vec<RuntimeValue>,
    limits: ExecutionLimits,
) -> Result<RuntimeValue, ExecutionError> {
    execute_detailed(program, function, arguments, limits).map(|report| report.value)
}

/// Executes MIR and returns the decimal status flags raised by all nested calls.
pub fn execute_detailed(
    program: &MirProgram,
    function: &str,
    arguments: Vec<RuntimeValue>,
    limits: ExecutionLimits,
) -> Result<ExecutionReport, ExecutionError> {
    program.verify().map_err(|errors| {
        let first = &errors[0];
        ExecutionError {
            function: first.function.clone(),
            block: first.block,
            span: Span::new(0, 0),
            message: format!("invalid MIR: {}", first.message),
        }
    })?;
    let mut interpreter = Interpreter {
        program,
        remaining_steps: limits.max_steps,
        limits,
        decimal_status: DecimalStatus::default(),
        float_status: FloatStatus::default(),
        numeric_bits_in_use: 0,
        memory_bytes_in_use: 0,
    };
    let value = interpreter.execute_function(function, arguments, 0)?;
    Ok(ExecutionReport {
        value,
        decimal_status: interpreter.decimal_status,
        float_status: interpreter.float_status,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::numeric::NumericType;
    use crate::numeric_runtime::interval::Interval64;

    fn add_program() -> MirProgram {
        MirProgram {
            functions: vec![MirFunction {
                name: "sumar".into(),
                signature: super::super::MirSignature {
                    parameters: vec![
                        MirType::Integer {
                            bits: 64,
                            signed: true,
                        },
                        MirType::Integer {
                            bits: 64,
                            signed: true,
                        },
                    ],
                    result: MirType::Integer {
                        bits: 64,
                        signed: true,
                    },
                },
                entry: BlockId(0),
                blocks: vec![super::super::MirBlock {
                    id: BlockId(0),
                    parameters: vec![
                        (
                            ValueId(0),
                            MirType::Integer {
                                bits: 64,
                                signed: true,
                            },
                        ),
                        (
                            ValueId(1),
                            MirType::Integer {
                                bits: 64,
                                signed: true,
                            },
                        ),
                    ],
                    instructions: vec![super::super::MirInstruction {
                        result: ValueId(2),
                        ty: MirType::Integer {
                            bits: 64,
                            signed: true,
                        },
                        operation: MirOperation::Binary {
                            operator: "+".into(),
                            left: ValueId(0),
                            right: ValueId(1),
                            contract: Some(NumericContract::checked(NumericType::I64)),
                            resolution: None,
                            adjustments: Vec::new(),
                        },
                        span: Span::new(4, 9),
                    }],
                    terminator: MirTerminator::Return(Some(ValueId(2))),
                }],
                contracts: Vec::new(),
            }],
        }
    }

    fn i64_value(value: i64) -> RuntimeValue {
        RuntimeValue::Numeric(NumericValue::integer(NumericType::I64, BigInt::from(value)).unwrap())
    }

    #[test]
    fn executes_numeric_mir_function() {
        let result = execute(
            &add_program(),
            "sumar",
            vec![i64_value(20), i64_value(22)],
            ExecutionLimits::default(),
        )
        .unwrap();
        assert_eq!(result, i64_value(42));
    }

    #[test]
    fn rejects_wrong_argument_type() {
        let result = execute(
            &add_program(),
            "sumar",
            vec![RuntimeValue::Boolean(true), i64_value(22)],
            ExecutionLimits::default(),
        );
        assert!(result.unwrap_err().message.contains("argument type"));
    }

    fn lower_source(source: &str) -> MirProgram {
        let (program, diagnostics) = crate::program::parse_program(source);
        assert!(diagnostics.is_empty(), "parse: {diagnostics:#?}");
        let resolution = crate::symbols::resolve(&program);
        assert!(
            resolution.is_valid(),
            "resolve: {:#?}",
            resolution.diagnostics
        );
        let hir = crate::hir::lower_program(&program, &resolution).expect("HIR lowering");
        crate::mir::lower::lower(&hir).expect("MIR lowering")
    }

    #[test]
    fn executes_complex_interval_and_rational_source_constructors() {
        use crate::numeric_runtime::float::FloatFormat;

        let program = lower_source(concat!(
            "funcion complejo() -> Complejo128:\n",
            "    retornar Complejo128(1.0, -2.0)\n",
            "funcion intervalo() -> Intervalo64:\n",
            "    retornar Intervalo64(-1.0, 2.0)\n",
            "funcion mitad() -> Racional:\n",
            "    retornar Racional(1, 2)\n",
            "funcion f16() -> Real16:\n",
            "    retornar Real16(1.5)\n",
            "funcion bf16() -> BFloat16:\n",
            "    retornar BFloat16(2.5)\n",
            "funcion decimal32() -> Decimal32:\n",
            "    retornar Decimal32(1.25)\n",
            "funcion decimal64() -> Decimal64:\n",
            "    retornar Decimal64(2.5)\n",
            "funcion complejo64() -> Complejo64:\n",
            "    retornar Complejo64(1.0, 2.0)\n",
            "funcion intervalo32() -> Intervalo32:\n",
            "    retornar Intervalo32(-1.0, 2.0)\n",
            "funcion int4() -> CuantizadoInt4:\n",
            "    retornar CuantizadoInt4(-7, 0.125, 0)\n",
            "funcion uint8() -> CuantizadoNatural8:\n",
            "    retornar CuantizadoNatural8(255, 0.25, 128)\n",
            "funcion cuantizado() -> CuantizadoInt8:\n",
            "    retornar CuantizadoInt8(2, 0.5, 0)\n",
            "funcion sumar_cuantizados() -> CuantizadoInt8:\n",
            "    retornar CuantizadoInt8(2, 0.5, 0) + CuantizadoInt8(2, 0.5, 0)\n",
            "principal:\n",
            "    let z = complejo()\n",
            "    let i = intervalo()\n",
            "    let r = mitad()\n",
            "    let f = f16()\n",
            "    let b = bf16()\n",
            "    let d32 = decimal32()\n",
            "    let d64 = decimal64()\n",
            "    let z64 = complejo64()\n",
            "    let i32 = intervalo32()\n",
            "    let q4 = int4()\n",
            "    let qu8 = uint8()\n",
            "    let q = cuantizado()\n",
            "    let qs = sumar_cuantizados()\n",
        ));
        let complex =
            execute(&program, "complejo", Vec::new(), ExecutionLimits::default()).unwrap();
        assert!(
            matches!(complex, RuntimeValue::Numeric(NumericValue::Complex128(value))
            if value.re == 1.0 && value.im == -2.0)
        );

        let interval = execute(
            &program,
            "intervalo",
            Vec::new(),
            ExecutionLimits::default(),
        )
        .unwrap();
        assert!(
            matches!(interval, RuntimeValue::Numeric(NumericValue::Interval64(value))
            if value.lower() <= -1.0 && value.upper() >= 2.0)
        );

        let rational = execute(&program, "mitad", Vec::new(), ExecutionLimits::default()).unwrap();
        assert_eq!(
            rational,
            RuntimeValue::Numeric(NumericValue::Rational(
                crate::numeric_runtime::Rational::new(1, 2).unwrap(),
            )),
        );

        let f16 = execute(&program, "f16", Vec::new(), ExecutionLimits::default()).unwrap();
        assert!(
            matches!(f16, RuntimeValue::Numeric(NumericValue::Float(value))
            if value.format() == FloatFormat::F16 && value.to_f64() == 1.5)
        );

        let bf16 = execute(&program, "bf16", Vec::new(), ExecutionLimits::default()).unwrap();
        assert!(
            matches!(bf16, RuntimeValue::Numeric(NumericValue::Float(value))
            if value.format() == FloatFormat::BF16 && value.to_f64() == 2.5)
        );

        let decimal32 = execute(
            &program,
            "decimal32",
            Vec::new(),
            ExecutionLimits::default(),
        )
        .unwrap();
        assert!(matches!(
            decimal32,
            RuntimeValue::Numeric(NumericValue::Decimal {
                format: DecimalFormat::Decimal32,
                ..
            })
        ));
        let decimal64 = execute(
            &program,
            "decimal64",
            Vec::new(),
            ExecutionLimits::default(),
        )
        .unwrap();
        assert!(matches!(
            decimal64,
            RuntimeValue::Numeric(NumericValue::Decimal {
                format: DecimalFormat::Decimal64,
                ..
            })
        ));

        let complex64 = execute(
            &program,
            "complejo64",
            Vec::new(),
            ExecutionLimits::default(),
        )
        .unwrap();
        assert!(
            matches!(complex64, RuntimeValue::Numeric(NumericValue::Complex64(value))
            if value.re == 1.0 && value.im == 2.0)
        );

        let interval32 = execute(
            &program,
            "intervalo32",
            Vec::new(),
            ExecutionLimits::default(),
        )
        .unwrap();
        assert!(
            matches!(interval32, RuntimeValue::Numeric(NumericValue::Interval32(value))
            if value.lower() <= -1.0 && value.upper() >= 2.0)
        );

        let int4 = execute(&program, "int4", Vec::new(), ExecutionLimits::default()).unwrap();
        assert!(
            matches!(int4, RuntimeValue::Numeric(NumericValue::Quantized(value))
            if value.dequantize() == -0.875)
        );
        let uint8 = execute(&program, "uint8", Vec::new(), ExecutionLimits::default()).unwrap();
        assert!(
            matches!(uint8, RuntimeValue::Numeric(NumericValue::Quantized(value))
            if value.dequantize() == 31.75)
        );

        let quantized = execute(
            &program,
            "cuantizado",
            Vec::new(),
            ExecutionLimits::default(),
        )
        .unwrap();
        assert!(
            matches!(quantized, RuntimeValue::Numeric(NumericValue::Quantized(value))
            if value.dequantize() == 1.0)
        );

        let quantized_sum = execute(
            &program,
            "sumar_cuantizados",
            Vec::new(),
            ExecutionLimits::default(),
        )
        .unwrap();
        assert!(
            matches!(quantized_sum, RuntimeValue::Numeric(NumericValue::Quantized(value))
            if value.dequantize() == 2.0)
        );

        assert_eq!(
            execute(
                &program,
                "__aflyx_principal",
                Vec::new(),
                ExecutionLimits::default()
            )
            .unwrap(),
            RuntimeValue::Unit,
        );
    }

    #[test]
    fn executes_bigint_radix_literals_without_losing_their_base() {
        let program = lower_source(concat!(
            "funcion hexadecimal() -> EnteroArbitrario:\n",
            "    retornar 0xff\n",
            "funcion binario() -> EnteroArbitrario:\n",
            "    retornar 0b1010\n",
            "funcion octal() -> EnteroArbitrario:\n",
            "    retornar 0o755\n",
            "principal:\n",
            "    let h = hexadecimal()\n",
            "    let b = binario()\n",
            "    let octal_result = octal()\n",
        ));
        for (function, expected) in [("hexadecimal", "255"), ("binario", "10"), ("octal", "493")] {
            let result =
                execute(&program, function, Vec::new(), ExecutionLimits::default()).unwrap();
            assert!(
                matches!(result, RuntimeValue::Numeric(NumericValue::BigInt(ref value))
                if value.to_string_radix(10).unwrap() == expected)
            );
        }
    }

    #[test]
    fn executes_source_to_mir_with_preconditions_postconditions_and_calls() {
        let program = lower_source(concat!(
            "funcion sumar(x: Entero64, z: Entero64) -> Entero64:\n",
            "    requiere x >= 0\n",
            "    garantiza resultado == x + z\n",
            "    retornar x + z\n",
            "principal:\n",
            "    let salida = sumar(20, 22)\n",
        ));
        let result = execute(
            &program,
            "sumar",
            vec![i64_value(20), i64_value(22)],
            ExecutionLimits::default(),
        )
        .unwrap();
        assert_eq!(result, i64_value(42));
        let principal = execute(
            &program,
            "__aflyx_principal",
            Vec::new(),
            ExecutionLimits::default(),
        )
        .unwrap();
        assert_eq!(principal, RuntimeValue::Unit);
        let rejected = execute(
            &program,
            "sumar",
            vec![i64_value(-1), i64_value(22)],
            ExecutionLimits::default(),
        );
        assert!(rejected.unwrap_err().message.contains("precondition"));
    }

    #[test]
    fn executes_branch_ssa_and_loop_backedges() {
        let program = lower_source(concat!(
            "funcion maximo(x: Entero64, z: Entero64) -> Entero64:\n",
            "    si x > z:\n",
            "        retornar x\n",
            "    sino:\n",
            "        retornar z\n",
            "funcion contar(n: Entero64) -> Entero64:\n",
            "    var i: Entero64 = 0\n",
            "    mientras i < n:\n",
            "        i = i + 1\n",
            "    retornar i\n",
            "principal:\n",
            "    let salida = contar(5)\n",
        ));
        let max = execute(
            &program,
            "maximo",
            vec![i64_value(9), i64_value(4)],
            ExecutionLimits::default(),
        )
        .unwrap();
        assert_eq!(max, i64_value(9));
        let count = execute(
            &program,
            "contar",
            vec![i64_value(5)],
            ExecutionLimits::default(),
        )
        .unwrap();
        assert_eq!(count, i64_value(5));
    }

    fn text_concat_program() -> MirProgram {
        MirProgram {
            functions: vec![MirFunction {
                name: "concatenar".into(),
                signature: super::super::MirSignature {
                    parameters: vec![MirType::Text, MirType::Text],
                    result: MirType::Text,
                },
                entry: BlockId(0),
                blocks: vec![super::super::MirBlock {
                    id: BlockId(0),
                    parameters: vec![(ValueId(0), MirType::Text), (ValueId(1), MirType::Text)],
                    instructions: vec![super::super::MirInstruction {
                        result: ValueId(2),
                        ty: MirType::Text,
                        operation: MirOperation::Binary {
                            operator: "+".into(),
                            left: ValueId(0),
                            right: ValueId(1),
                            contract: None,
                            resolution: None,
                            adjustments: Vec::new(),
                        },
                        span: Span::new(0, 1),
                    }],
                    terminator: MirTerminator::Return(Some(ValueId(2))),
                }],
                contracts: Vec::new(),
            }],
        }
    }

    fn numeric_binary_program(ty: NumericType, operator: &str) -> MirProgram {
        let mir_ty = MirType::Numeric(ty);
        MirProgram {
            functions: vec![MirFunction {
                name: "operar".into(),
                signature: super::super::MirSignature {
                    parameters: vec![mir_ty, mir_ty],
                    result: mir_ty,
                },
                entry: BlockId(0),
                blocks: vec![super::super::MirBlock {
                    id: BlockId(0),
                    parameters: vec![(ValueId(0), mir_ty), (ValueId(1), mir_ty)],
                    instructions: vec![super::super::MirInstruction {
                        result: ValueId(2),
                        ty: mir_ty,
                        operation: MirOperation::Binary {
                            operator: operator.into(),
                            left: ValueId(0),
                            right: ValueId(1),
                            contract: mir_ty.numeric_type().map(NumericContract::checked),
                            resolution: None,
                            adjustments: Vec::new(),
                        },
                        span: Span::new(10, 15),
                    }],
                    terminator: MirTerminator::Return(Some(ValueId(2))),
                }],
                contracts: Vec::new(),
            }],
        }
    }

    fn run_numeric_binary(
        ty: NumericType,
        operator: &str,
        left: NumericValue,
        right: NumericValue,
    ) -> NumericValue {
        match execute(
            &numeric_binary_program(ty, operator),
            "operar",
            vec![RuntimeValue::Numeric(left), RuntimeValue::Numeric(right)],
            ExecutionLimits::default(),
        )
        .expect("numeric MIR execution")
        {
            RuntimeValue::Numeric(value) => value,
            other => panic!("expected numeric result, got {other:?}"),
        }
    }

    #[test]
    fn executes_every_numeric_runtime_domain_through_mir() {
        use crate::numeric_runtime::{
            Rational,
            complex::{Complex64, Complex128},
            decimal::{DecimalContext, DecimalFormat, DecimalValue},
            float::{BinaryFloat, FloatFormat},
            interval::{Interval32, Interval64},
            quantized::{Quantized, QuantizedDType},
        };

        let bigint_a =
            NumericValue::BigInt(BigInteger::parse("100000000000000000000", 10).unwrap());
        let bigint_b = NumericValue::BigInt(BigInteger::parse("7", 10).unwrap());
        let bigint = run_numeric_binary(NumericType::BigInt, "+", bigint_a, bigint_b);
        assert!(matches!(bigint, NumericValue::BigInt(ref value)
            if value.to_string_radix(10).unwrap() == "100000000000000000007"));

        let rational_a = NumericValue::Rational(Rational::new(1, 3).unwrap());
        let rational_b = NumericValue::Rational(Rational::new(1, 6).unwrap());
        let rational = run_numeric_binary(NumericType::Rational, "+", rational_a, rational_b);
        assert_eq!(
            rational,
            NumericValue::Rational(Rational::new(1, 2).unwrap())
        );

        let decimal_context = DecimalContext::decimal32();
        let decimal_a = DecimalValue::parse("1.2", decimal_context).unwrap().value;
        let decimal_b = DecimalValue::parse("2.3", decimal_context).unwrap().value;
        let decimal = run_numeric_binary(
            NumericType::Decimal32,
            "+",
            NumericValue::Decimal {
                format: DecimalFormat::Decimal32,
                value: decimal_a,
            },
            NumericValue::Decimal {
                format: DecimalFormat::Decimal32,
                value: decimal_b,
            },
        );
        let decimal_expected = DecimalValue::parse("3.5", decimal_context).unwrap().value;
        assert_eq!(
            decimal,
            NumericValue::Decimal {
                format: DecimalFormat::Decimal32,
                value: decimal_expected,
            }
        );

        for (ty, format) in [
            (NumericType::F16, FloatFormat::F16),
            (NumericType::BF16, FloatFormat::BF16),
            (NumericType::F32, FloatFormat::F32),
            (NumericType::F64, FloatFormat::F64),
        ] {
            let left = NumericValue::Float(BinaryFloat::from_f64(1.5, format));
            let right = NumericValue::Float(BinaryFloat::from_f64(2.25, format));
            let result = run_numeric_binary(ty, "+", left, right);
            assert!(matches!(result, NumericValue::Float(value) if value.to_f64() == 3.75));
        }

        let complex64 = run_numeric_binary(
            NumericType::C64,
            "+",
            NumericValue::Complex64(Complex64::new(1.0, 2.0)),
            NumericValue::Complex64(Complex64::new(3.0, 4.0)),
        );
        assert!(matches!(complex64, NumericValue::Complex64(value)
            if value.re == 4.0 && value.im == 6.0));

        let complex128 = run_numeric_binary(
            NumericType::C128,
            "+",
            NumericValue::Complex128(Complex128::new(1.0, -2.0)),
            NumericValue::Complex128(Complex128::new(3.0, 4.0)),
        );
        assert!(matches!(complex128, NumericValue::Complex128(value)
            if value.re == 4.0 && value.im == 2.0));

        let interval32 = run_numeric_binary(
            NumericType::Interval32,
            "+",
            NumericValue::Interval32(Interval32::new(1.0, 2.0).unwrap()),
            NumericValue::Interval32(Interval32::new(3.0, 4.0).unwrap()),
        );
        assert!(matches!(interval32, NumericValue::Interval32(value)
            if value.lower() <= 4.0 && value.upper() >= 6.0));

        let interval64 = run_numeric_binary(
            NumericType::Interval64,
            "+",
            NumericValue::Interval64(Interval64::new(1.0, 2.0).unwrap()),
            NumericValue::Interval64(Interval64::new(3.0, 4.0).unwrap()),
        );
        assert!(matches!(interval64, NumericValue::Interval64(value)
            if value.lower() <= 4.0 && value.upper() >= 6.0));

        for dtype in [
            QuantizedDType::QInt4,
            QuantizedDType::QInt8,
            QuantizedDType::QUInt8,
        ] {
            let ty = match dtype {
                QuantizedDType::QInt4 => NumericType::QInt4,
                QuantizedDType::QInt8 => NumericType::QInt8,
                QuantizedDType::QUInt8 => NumericType::QUInt8,
            };
            let left = NumericValue::Quantized(Quantized::new(dtype, 2, 0.5, 0).unwrap());
            let right = NumericValue::Quantized(Quantized::new(dtype, 2, 0.5, 0).unwrap());
            let result = run_numeric_binary(ty, "+", left.clone(), right.clone());
            assert!(matches!(result, NumericValue::Quantized(value)
                if (value.dequantize() - 2.0).abs() < 1e-6));
            let difference = run_numeric_binary(ty, "-", left.clone(), right.clone());
            assert!(matches!(difference, NumericValue::Quantized(value)
                if value.dequantize().abs() < 1e-6));
            let quotient = run_numeric_binary(ty, "/", left, right);
            assert!(matches!(quotient, NumericValue::Quantized(value)
                if (value.dequantize() - 1.0).abs() < 1e-6));
        }
    }

    #[test]
    fn unsigned_integer_source_types_lower_and_execute_at_all_widths() {
        let program = lower_source(concat!(
            "funcion sumar8(a: U8, b: U8) -> U8:\n",
            "    retornar a + b\n",
            "funcion sumar16(a: U16, b: U16) -> U16:\n",
            "    retornar a + b\n",
            "funcion sumar32(a: U32, b: U32) -> U32:\n",
            "    retornar a + b\n",
            "funcion sumar64(a: U64, b: U64) -> U64:\n",
            "    retornar a + b\n",
            "funcion sumar128(a: U128, b: U128) -> U128:\n",
            "    retornar a + b\n",
            "principal:\n",
            "    let a = sumar8(1, 2)\n",
            "    let b = sumar16(3, 4)\n",
            "    let c = sumar32(5, 6)\n",
            "    let d = sumar64(7, 8)\n",
            "    let e = sumar128(9, 10)\n",
        ));
        for (function, ty, value) in [
            ("sumar8", NumericType::U8, 3_u128),
            ("sumar16", NumericType::U16, 7_u128),
            ("sumar32", NumericType::U32, 11_u128),
            ("sumar64", NumericType::U64, 15_u128),
            ("sumar128", NumericType::U128, 19_u128),
        ] {
            let argument = |value| {
                RuntimeValue::Numeric(NumericValue::integer(ty, BigInt::from(value)).unwrap())
            };
            let result = execute(
                &program,
                function,
                vec![argument(1_u128), argument(value - 1)],
                ExecutionLimits::default(),
            )
            .unwrap();
            assert_eq!(result, argument(value));
        }
    }

    #[test]
    fn quantized_saturation_is_an_overflow_under_checked_contracts() {
        use crate::numeric_runtime::quantized::{Quantized, QuantizedDType};

        let left =
            NumericValue::Quantized(Quantized::new(QuantizedDType::QInt4, 7, 1.0, 0).unwrap());
        let right = left.clone();
        let program = numeric_binary_program(NumericType::QInt4, "+");
        let result = execute(
            &program,
            "operar",
            vec![RuntimeValue::Numeric(left), RuntimeValue::Numeric(right)],
            ExecutionLimits::default(),
        );
        assert!(result.unwrap_err().message.contains("overflow"));
    }

    #[test]
    fn signed_quantized_negation_is_checked_and_unsigned_is_rejected() {
        use crate::numeric_runtime::quantized::{Quantized, QuantizedDType};

        let result = eval_unary(
            RuntimeValue::Numeric(NumericValue::Quantized(
                Quantized::new(QuantizedDType::QInt8, 2, 0.5, 0).unwrap(),
            )),
            "-",
            MirType::Numeric(NumericType::QInt8),
        )
        .unwrap();
        assert!(
            matches!(result, RuntimeValue::Numeric(NumericValue::Quantized(value))
            if value.dequantize() == -1.0)
        );

        let unsigned = eval_unary(
            RuntimeValue::Numeric(NumericValue::Quantized(
                Quantized::new(QuantizedDType::QUInt8, 2, 0.5, 0).unwrap(),
            )),
            "-",
            MirType::Numeric(NumericType::QUInt8),
        );
        assert!(unsigned.is_err());
    }

    #[test]
    fn quantized_values_convert_with_explicit_scale_zero_point_and_saturation() {
        use crate::numeric_runtime::{
            Rational,
            decimal::{DecimalContext, DecimalFormat, DecimalValue},
            float::{BinaryFloat, FloatFormat},
            interval::Interval64,
            quantized::{Quantized, QuantizedDType},
        };

        let quantized =
            NumericValue::Quantized(Quantized::new(QuantizedDType::QInt8, 3, 0.5, 0).unwrap());
        let as_float = quantized
            .convert_to(
                NumericType::F64,
                RoundingMode::TiesToEven,
                OverflowMode::Checked,
            )
            .unwrap();
        assert!(matches!(as_float, NumericValue::Float(value) if value.to_f64() == 1.5));

        let as_rational = quantized
            .convert_to(
                NumericType::Rational,
                RoundingMode::TiesToEven,
                OverflowMode::Checked,
            )
            .unwrap();
        assert_eq!(
            as_rational,
            NumericValue::Rational(Rational::new(3, 2).unwrap())
        );

        let as_decimal = quantized
            .convert_to(
                NumericType::Decimal32,
                RoundingMode::TiesToEven,
                OverflowMode::Checked,
            )
            .unwrap();
        let decimal = DecimalValue::parse("1.5", DecimalContext::decimal32())
            .unwrap()
            .value;
        assert_eq!(
            as_decimal,
            NumericValue::Decimal {
                format: DecimalFormat::Decimal32,
                value: decimal,
            }
        );

        let as_interval = quantized
            .convert_to(
                NumericType::Interval64,
                RoundingMode::Outward,
                OverflowMode::Checked,
            )
            .unwrap();
        assert!(matches!(as_interval, NumericValue::Interval64(value) if value.contains(1.5)));

        let source = NumericValue::Float(BinaryFloat::from_f64(100.0, FloatFormat::F64));
        let saturated = source
            .quantize_to(NumericType::QInt4, 1.0, 0, RoundingMode::TiesToEven)
            .unwrap();
        assert!(saturated.saturated);
        assert_eq!(saturated.value.raw(), 7);

        let _ = Interval64::point(1.5).unwrap();
    }

    #[test]
    fn interval_elementary_operations_execute_through_mir_unary_dispatch() {
        let interval =
            RuntimeValue::Numeric(NumericValue::Interval64(Interval64::new(1.0, 4.0).unwrap()));
        let sqrt = eval_unary(
            interval.clone(),
            "sqrt",
            MirType::Numeric(NumericType::Interval64),
        )
        .unwrap();
        assert!(matches!(
            sqrt,
            RuntimeValue::Numeric(NumericValue::Interval64(value))
                if value.contains(1.0) && value.contains(2.0)
        ));

        let sine = eval_unary(interval, "sin", MirType::Numeric(NumericType::Interval64)).unwrap();
        assert!(matches!(
            sine,
            RuntimeValue::Numeric(NumericValue::Interval64(value))
                if value.lower() <= -1.0 && value.upper() >= 1.0
        ));
    }

    #[test]
    fn empty_interval_values_survive_abs_negation_and_conversion() {
        let empty = NumericValue::Interval64(Interval64::empty());
        assert!(empty.is_finite());
        assert!(matches!(
            empty.abs(OverflowMode::Checked, RoundingMode::Outward).unwrap(),
            NumericValue::Interval64(value) if value.is_empty()
        ));
        assert!(matches!(
            empty.negate(OverflowMode::Checked).unwrap(),
            NumericValue::Interval64(value) if value.is_empty()
        ));
        assert!(matches!(
            empty.convert_to(
                NumericType::Interval32,
                RoundingMode::Outward,
                OverflowMode::Checked,
            ).unwrap(),
            NumericValue::Interval32(value) if value.is_empty()
        ));
    }

    #[test]
    fn complex_and_binary_float_elementary_functions_execute() {
        use crate::numeric_runtime::float::FloatFormat;

        let conjugate = eval_unary(
            RuntimeValue::Numeric(NumericValue::Complex64(Complex64::new(1.0, 2.0))),
            "conjugado",
            MirType::Numeric(NumericType::C64),
        )
        .unwrap();
        assert_eq!(
            conjugate,
            RuntimeValue::Numeric(NumericValue::Complex64(Complex64::new(1.0, -2.0))),
        );

        let square_root = eval_unary(
            RuntimeValue::Numeric(NumericValue::Complex128(Complex128::new(0.0, 1.0))),
            "sqrt",
            MirType::Numeric(NumericType::C128),
        )
        .unwrap();
        assert!(
            matches!(square_root, RuntimeValue::Numeric(NumericValue::Complex128(value))
            if (value.re - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-12
                && (value.im - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-12)
        );

        let real_sqrt = eval_unary(
            RuntimeValue::Numeric(NumericValue::Float(BinaryFloat::from_f64(
                9.0,
                FloatFormat::F64,
            ))),
            "sqrt",
            MirType::Numeric(NumericType::F64),
        )
        .unwrap();
        assert!(
            matches!(real_sqrt, RuntimeValue::Numeric(NumericValue::Float(value))
            if value.to_f64() == 3.0)
        );
    }

    #[test]
    fn decimal_casts_preserve_rounding_status_flags() {
        let program = lower_source(concat!(
            "funcion decimalizar() -> Decimal32:\n",
            "    retornar Decimal32(1.0 / 3.0)\n",
            "principal:\n",
            "    let resultado = decimalizar()\n",
        ));
        let report = execute_detailed(
            &program,
            "decimalizar",
            Vec::new(),
            ExecutionLimits::default(),
        )
        .unwrap();
        assert!(report.decimal_status.inexact);
        assert!(report.decimal_status.rounded);
    }

    #[test]
    fn floating_casts_report_rounding_and_subnormal_status() {
        let program = lower_source(concat!(
            "funcion reducir() -> Real32:\n",
            "    retornar Real32(0.1)\n",
            "principal:\n",
            "    let valor = reducir()\n",
        ));
        let report =
            execute_detailed(&program, "reducir", Vec::new(), ExecutionLimits::default()).unwrap();
        assert!(report.float_status.inexact);
        assert!(report.float_status.rounded);
    }

    #[test]
    fn floating_status_reports_ieee_exceptions_and_exact_subnormals() {
        use crate::numeric_runtime::float::FloatFormat;

        let divide = |left: f64, right: f64| {
            NumericValue::Float(BinaryFloat::from_f64(left, FloatFormat::F64))
                .binary_with_status(
                    &NumericValue::Float(BinaryFloat::from_f64(right, FloatFormat::F64)),
                    NumericOperator::Divide,
                    NumericContract::checked(NumericType::F64),
                )
                .unwrap()
        };
        let (_, inexact) = divide(1.0, 3.0);
        assert!(inexact.inexact && inexact.rounded);

        let (_, division_by_zero) = divide(1.0, 0.0);
        assert!(division_by_zero.division_by_zero);

        let (_, invalid) = divide(0.0, 0.0);
        assert!(invalid.invalid);

        let (overflow_value, overflow) =
            NumericValue::Float(BinaryFloat::from_f64(f64::from(f32::MAX), FloatFormat::F32))
                .binary_with_status(
                    &NumericValue::Float(BinaryFloat::from_f64(2.0, FloatFormat::F32)),
                    NumericOperator::Multiply,
                    NumericContract::checked(NumericType::F32),
                )
                .unwrap();
        assert!(overflow.overflow);
        assert!(
            matches!(overflow_value, NumericValue::Float(value) if value.to_f64().is_infinite())
        );

        let min_subnormal = f64::from(f32::from_bits(1));
        let (_, underflow) =
            NumericValue::Float(BinaryFloat::from_f64(min_subnormal, FloatFormat::F32))
                .binary_with_status(
                    &NumericValue::Float(BinaryFloat::from_f64(0.5, FloatFormat::F32)),
                    NumericOperator::Multiply,
                    NumericContract::checked(NumericType::F32),
                )
                .unwrap();
        assert!(underflow.underflow && underflow.inexact);

        let (_, exact_subnormal) =
            NumericValue::Float(BinaryFloat::from_f64(min_subnormal, FloatFormat::F32))
                .binary_with_status(
                    &NumericValue::Float(BinaryFloat::from_f64(1.0, FloatFormat::F32)),
                    NumericOperator::Multiply,
                    {
                        let mut contract = NumericContract::checked(NumericType::F32);
                        contract.trap_fp_exceptions = true;
                        contract
                    },
                )
                .unwrap();
        assert!(exact_subnormal.subnormal);
        assert!(!exact_subnormal.any());
    }

    #[test]
    fn decimal_status_flags_survive_mir_execution() {
        use crate::numeric_runtime::decimal::{DecimalContext, DecimalFormat, DecimalValue};

        let context = DecimalContext::decimal32();
        let one = DecimalValue::parse("1", context).unwrap().value;
        let three = DecimalValue::parse("3", context).unwrap().value;
        let program = numeric_binary_program(NumericType::Decimal32, "/");
        let report = execute_detailed(
            &program,
            "operar",
            vec![
                RuntimeValue::Numeric(NumericValue::Decimal {
                    format: DecimalFormat::Decimal32,
                    value: one,
                }),
                RuntimeValue::Numeric(NumericValue::Decimal {
                    format: DecimalFormat::Decimal32,
                    value: three,
                }),
            ],
            ExecutionLimits::default(),
        )
        .unwrap();
        assert!(report.decimal_status.inexact);
        assert!(report.decimal_status.rounded);
        assert!(matches!(
            report.value,
            RuntimeValue::Numeric(NumericValue::Decimal { .. })
        ));
    }

    #[test]
    fn exact_rational_to_integer_conversions_obey_each_rounding_mode() {
        use crate::numeric_runtime::{Rational, float::FloatFormat};

        let convert = |numerator: i64, denominator: i64, rounding| {
            NumericValue::Rational(Rational::new(numerator, denominator).unwrap())
                .convert_to(NumericType::I32, rounding, OverflowMode::Checked)
                .unwrap()
        };
        let integer = |value| NumericValue::integer(NumericType::I32, BigInt::from(value)).unwrap();

        assert_eq!(convert(5, 2, RoundingMode::TiesToEven), integer(2));
        assert_eq!(convert(7, 2, RoundingMode::TiesToEven), integer(4));
        assert_eq!(convert(-5, 2, RoundingMode::TiesToEven), integer(-2));
        assert_eq!(convert(-3, 2, RoundingMode::TiesAway), integer(-2));
        assert_eq!(convert(3, 2, RoundingMode::TowardZero), integer(1));
        assert_eq!(convert(3, 2, RoundingMode::TowardPositive), integer(2));
        assert_eq!(convert(-3, 2, RoundingMode::TowardNegative), integer(-2));
        assert!(
            NumericValue::Rational(Rational::new(i128::MAX, 1).unwrap())
                .convert_to(
                    NumericType::I8,
                    RoundingMode::TiesToEven,
                    OverflowMode::Checked
                )
                .is_err()
        );

        let binary_float = NumericValue::Float(BinaryFloat::from_f64(0.1, FloatFormat::F64));
        let exact_rational = binary_float
            .convert_to(
                NumericType::Rational,
                RoundingMode::TiesToEven,
                OverflowMode::Checked,
            )
            .unwrap();
        assert_eq!(
            exact_rational,
            NumericValue::Rational(
                Rational::new(3_602_879_701_896_397_i64, 36_028_797_018_963_968_i64).unwrap(),
            ),
        );

        let decimal = DecimalValue::parse("2.5", DecimalContext::decimal32())
            .unwrap()
            .value;
        let rounded_decimal = NumericValue::Decimal {
            format: DecimalFormat::Decimal32,
            value: decimal,
        }
        .convert_to(
            NumericType::I32,
            RoundingMode::TiesToEven,
            OverflowMode::Checked,
        )
        .unwrap();
        assert_eq!(rounded_decimal, integer(2));
    }

    #[test]
    fn enforces_integer_overflow_and_division_contracts_at_runtime() {
        let overflow_program = numeric_binary_program(NumericType::U8, "+");
        let u8_value = |value| NumericValue::integer(NumericType::U8, BigInt::from(value)).unwrap();
        let overflow = execute(
            &overflow_program,
            "operar",
            vec![
                RuntimeValue::Numeric(u8_value(250_u16)),
                RuntimeValue::Numeric(u8_value(10_u16)),
            ],
            ExecutionLimits::default(),
        );
        let overflow_error = overflow.unwrap_err();
        assert!(
            overflow_error.message.contains("overflow"),
            "{overflow_error}"
        );

        let division_program = numeric_binary_program(NumericType::I64, "/");
        let division = execute(
            &division_program,
            "operar",
            vec![i64_value(10), i64_value(0)],
            ExecutionLimits::default(),
        );
        assert!(division.unwrap_err().message.contains("division by zero"));
    }

    #[test]
    fn rejects_false_postconditions_after_execution() {
        let program = lower_source(concat!(
            "funcion identidad(x: Entero64) -> Entero64:\n",
            "    garantiza resultado > x\n",
            "    retornar x\n",
            "principal:\n",
            "    let salida = identidad(5)\n",
        ));
        let result = execute(
            &program,
            "identidad",
            vec![i64_value(5)],
            ExecutionLimits::default(),
        );
        assert!(result.unwrap_err().message.contains("postcondition"));
    }

    #[test]
    fn enforces_bigint_bit_budget_before_and_after_operations() {
        let program = numeric_binary_program(NumericType::BigInt, "*");
        let value = |text: &str| {
            RuntimeValue::Numeric(NumericValue::BigInt(BigInteger::parse(text, 10).unwrap()))
        };
        let result = execute(
            &program,
            "operar",
            vec![value("65535"), value("65535")],
            ExecutionLimits {
                max_steps: 100,
                max_call_depth: 8,
                max_numeric_bits: 24,
                max_total_numeric_bits: 64_000_000,
                max_memory_bytes: 64 * 1024 * 1024,
            },
        );
        assert!(result.unwrap_err().message.contains("bit budget"));
    }

    #[test]
    fn rational_growth_preflight_accepts_a_result_within_the_exact_budget() {
        let program = numeric_binary_program(NumericType::Rational, "+");
        let half = RuntimeValue::Numeric(NumericValue::Rational(
            crate::numeric_runtime::Rational::new(1, 2).unwrap(),
        ));
        let report = execute_detailed(
            &program,
            "operar",
            vec![half.clone(), half],
            ExecutionLimits {
                max_steps: 100,
                max_call_depth: 8,
                max_numeric_bits: 8,
                max_total_numeric_bits: 64_000_000,
                max_memory_bytes: 64 * 1024 * 1024,
            },
        )
        .unwrap();
        assert_eq!(
            report.value,
            RuntimeValue::Numeric(NumericValue::Rational(
                crate::numeric_runtime::Rational::integer(1),
            ))
        );
    }

    #[test]
    fn decimal_bigint_literal_bit_bound_is_tight_and_conservative() {
        assert_eq!(big_integer_literal_bit_bound("0b101010"), 6);
        assert_eq!(big_integer_literal_bit_bound("0o777"), 9);
        assert_eq!(big_integer_literal_bit_bound("0xff"), 8);
        assert_eq!(big_integer_literal_bit_bound("9"), 4);
        assert!(big_integer_literal_bit_bound(&"9".repeat(1_000)) >= 3_322);
        assert!(big_integer_literal_bit_bound(&"9".repeat(1_000)) <= 3_323);
    }

    #[test]
    fn bigint_unit_power_does_not_consume_growth_budget() {
        let program = numeric_binary_program(NumericType::BigInt, "**");
        let value = |text: &str| {
            RuntimeValue::Numeric(NumericValue::BigInt(BigInteger::parse(text, 10).unwrap()))
        };
        let report = execute(
            &program,
            "operar",
            vec![value("1"), value("1000")],
            ExecutionLimits {
                max_steps: 100,
                max_call_depth: 8,
                max_numeric_bits: 64,
                max_total_numeric_bits: 64_000_000,
                max_memory_bytes: 64 * 1024 * 1024,
            },
        )
        .unwrap();
        assert_eq!(
            report,
            RuntimeValue::Numeric(NumericValue::BigInt(BigInteger::parse("1", 10).unwrap()))
        );
    }

    #[test]
    fn rejects_bigint_shift_before_allocating_past_the_numeric_budget() {
        let program = numeric_binary_program(NumericType::BigInt, "<<");
        let value = |text: &str| {
            RuntimeValue::Numeric(NumericValue::BigInt(BigInteger::parse(text, 10).unwrap()))
        };
        let result = execute(
            &program,
            "operar",
            vec![value("1"), value("1000000")],
            ExecutionLimits {
                max_steps: 100,
                max_call_depth: 8,
                max_numeric_bits: 64,
                max_total_numeric_bits: 64_000_000,
                max_memory_bytes: 64 * 1024 * 1024,
            },
        );
        assert!(result.unwrap_err().message.contains("bit budget"));
    }

    #[test]
    fn enforces_memory_budget_for_text_arguments() {
        let result = execute(
            &text_concat_program(),
            "concatenar",
            vec![
                RuntimeValue::Text("a".repeat(256)),
                RuntimeValue::Text("b".repeat(256)),
            ],
            ExecutionLimits {
                max_memory_bytes: 128,
                ..ExecutionLimits::default()
            },
        );
        assert!(
            result
                .unwrap_err()
                .message
                .contains("runtime memory budget")
        );
    }

    #[test]
    fn preflights_text_concatenation_memory() {
        let left = RuntimeValue::Text("a".repeat(64));
        let right = RuntimeValue::Text("b".repeat(64));
        let argument_memory = Interpreter::value_memory_bytes(&left)
            .saturating_add(Interpreter::value_memory_bytes(&right));
        let parameter_memory = Interpreter::text_memory_bytes(64).saturating_mul(2);
        let temporary_memory = Interpreter::text_memory_bytes(64).saturating_mul(2);
        let result_memory = Interpreter::text_memory_bytes(128);
        let max_memory_bytes = argument_memory
            .saturating_add(parameter_memory)
            .saturating_add(temporary_memory)
            .saturating_add(result_memory)
            .saturating_sub(1);
        let result = execute(
            &text_concat_program(),
            "concatenar",
            vec![left, right],
            ExecutionLimits {
                max_memory_bytes,
                ..ExecutionLimits::default()
            },
        );
        assert!(
            result
                .unwrap_err()
                .message
                .contains("runtime memory budget")
        );
    }

    #[test]
    fn enforces_total_numeric_bit_budget_across_live_values() {
        let program = numeric_binary_program(NumericType::U64, "+");
        let maximum = RuntimeValue::Numeric(
            NumericValue::integer(NumericType::U64, BigInt::from(u64::MAX)).unwrap(),
        );
        let zero = RuntimeValue::Numeric(
            NumericValue::integer(NumericType::U64, BigInt::from(0)).unwrap(),
        );
        let result = execute(
            &program,
            "operar",
            vec![maximum, zero],
            ExecutionLimits {
                max_steps: 100,
                max_call_depth: 8,
                max_numeric_bits: 1024,
                max_total_numeric_bits: 150,
                max_memory_bytes: 64 * 1024 * 1024,
            },
        );
        assert!(
            result
                .unwrap_err()
                .message
                .contains("total numeric bit budget")
        );
    }

    #[test]
    fn checks_instruction_budget() {
        let mut program = add_program();
        program.functions[0].blocks[0].instructions.clear();
        program.functions[0].blocks[0].terminator = MirTerminator::Jump {
            target: BlockId(1),
            arguments: vec![ValueId(0), ValueId(1)],
        };
        program.functions[0].blocks.push(super::super::MirBlock {
            id: BlockId(1),
            parameters: vec![
                (
                    ValueId(3),
                    MirType::Integer {
                        bits: 64,
                        signed: true,
                    },
                ),
                (
                    ValueId(4),
                    MirType::Integer {
                        bits: 64,
                        signed: true,
                    },
                ),
            ],
            instructions: Vec::new(),
            terminator: MirTerminator::Jump {
                target: BlockId(1),
                arguments: vec![ValueId(3), ValueId(4)],
            },
        });
        let result = execute(
            &program,
            "sumar",
            vec![i64_value(20), i64_value(22)],
            ExecutionLimits {
                max_steps: 3,
                max_call_depth: 8,
                max_numeric_bits: 1024,
                max_total_numeric_bits: 35,
                max_memory_bytes: 64 * 1024 * 1024,
            },
        );
        assert!(
            result
                .unwrap_err()
                .message
                .contains("execution step budget")
        );
    }
}
