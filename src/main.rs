#![forbid(unsafe_code)]

use std::{collections::HashSet, env, fs, path::Path, process};

use aflyx::{
    Diagnostic,
    cfg::build_program,
    contracts::{ContractObligationKind, ContractStatus, verify_contracts},
    hir::lower_program,
    parser::parse_expression,
    program::parse_program,
    semantic::analyze_with_resolution,
    symbols::resolve,
};

const USAGE: &str = "Aflyx compiler

Uso:
  aflyx --help
  aflyx --version
  aflyx expr <archivo.aflyx>
  aflyx check <archivo.aflyx>
  aflyx run <archivo.aflyx>
  aflyx verify <archivo.aflyx>
  aflyx vc <archivo.aflyx>

Comandos:
  expr   Analiza una expresión e imprime su AST.
  check  Valida sintaxis, semántica y representaciones intermedias.
  run    Ejecuta principal mediante el intérprete MIR seguro.
  verify Verifica contratos; UNKNOWN no se considera éxito.
  vc     Genera obligaciones MIR por ruta; no las demuestra.

Los archivos fuente deben utilizar la extensión .aflyx.";

fn display_width(text: &str) -> usize {
    text.chars().fold(0, |column, character| {
        if character == '\t' {
            column + (4 - column % 4)
        } else {
            column + 1
        }
    })
}

fn expand_tabs(text: &str) -> String {
    let mut expanded = String::new();
    let mut column = 0;
    for character in text.chars() {
        if character == '\t' {
            let spaces = 4 - column % 4;
            expanded.push_str(&" ".repeat(spaces));
            column += spaces;
        } else {
            expanded.push(character);
            column += 1;
        }
    }
    expanded
}

fn print_diagnostics(source: &str, diagnostics: &[Diagnostic]) {
    for diagnostic in diagnostics {
        let offset = diagnostic.span.start.min(source.len());
        let safe_offset = (0..=offset)
            .rev()
            .find(|candidate| source.is_char_boundary(*candidate))
            .unwrap_or(0);
        let prefix = &source[..safe_offset];
        let line = prefix.bytes().filter(|byte| *byte == b'\n').count() + 1;
        let line_start = prefix.rfind('\n').map_or(0, |index| index + 1);
        let line_end = source[safe_offset..]
            .find('\n')
            .map_or(source.len(), |index| safe_offset + index);
        let line_text = source[line_start..line_end]
            .strip_suffix('\r')
            .unwrap_or(&source[line_start..line_end]);
        let before = &source[line_start..safe_offset];
        let column = display_width(before) + 1;
        let end = diagnostic.span.end.min(source.len()).max(safe_offset);
        let safe_end = (safe_offset..=end)
            .rev()
            .find(|candidate| source.is_char_boundary(*candidate))
            .unwrap_or(safe_offset);
        let marked = source[safe_offset..safe_end]
            .split('\n')
            .next()
            .unwrap_or("");
        let underline_width = display_width(marked).max(1);
        let line_number_width = line.to_string().len();
        let underline = format!("^{}", "~".repeat(underline_width.saturating_sub(1)));

        eprintln!("error[{line}:{column}]: {}", diagnostic.message);
        eprintln!(" {:>line_number_width$} |", "");
        eprintln!("{line:>line_number_width$} | {}", expand_tabs(line_text));
        eprintln!(
            " {:>line_number_width$} | {}{}",
            "",
            " ".repeat(display_width(before)),
            underline
        );
    }
}
fn usage() {
    println!("{USAGE}");
}

fn fail(message: impl std::fmt::Display, code: i32) -> ! {
    eprintln!("{message}");
    process::exit(code);
}

fn analyze_source(source: &str) -> Result<aflyx::hir::HirProgram, Vec<Diagnostic>> {
    let (program, parse_diagnostics) = parse_program(source);
    if !parse_diagnostics.is_empty() {
        return Err(parse_diagnostics);
    }

    let resolution = resolve(&program);
    let mut diagnostics = analyze_with_resolution(&program, &resolution);
    let mut seen_diagnostics = diagnostics
        .iter()
        .map(|diagnostic| {
            (
                diagnostic.message.clone(),
                diagnostic.span.start,
                diagnostic.span.end,
            )
        })
        .collect::<HashSet<_>>();
    for diagnostic in resolution.diagnostics.iter().cloned() {
        if seen_diagnostics.insert((
            diagnostic.message.clone(),
            diagnostic.span.start,
            diagnostic.span.end,
        )) {
            diagnostics.push(diagnostic);
        }
    }

    let hir = if diagnostics.is_empty() {
        match lower_program(&program, &resolution) {
            Ok(hir) => Some(hir),
            Err(hir_diagnostics) => {
                diagnostics.extend(hir_diagnostics);
                None
            }
        }
    } else {
        None
    };

    if diagnostics.is_empty()
        && let Some(hir) = hir.as_ref()
        && let Err(errors) = aflyx::mir::lower::lower(hir)
    {
        diagnostics.extend(errors.into_iter().map(|error| Diagnostic {
            message: format!("MIR inválida en '{}': {}", error.function, error.message),
            span: error.span,
        }));
    }

    if diagnostics.is_empty() {
        for graph in build_program(&program) {
            if let Err(errors) = graph.validate() {
                diagnostics.extend(errors.into_iter().map(|error| Diagnostic {
                    message: format!("CFG inválido: {error:?}"),
                    span: aflyx::Span::new(0, 0),
                }));
            }
        }
    }

    if diagnostics.is_empty() {
        Ok(hir.expect("validated HIR must exist"))
    } else {
        Err(diagnostics)
    }
}

fn contract_status_name(status: ContractStatus) -> &'static str {
    match status {
        ContractStatus::Proven => "PROVEN",
        ContractStatus::Refuted => "REFUTED",
        ContractStatus::Unknown => "UNKNOWN",
        ContractStatus::Invalid => "INVALID",
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.len() == 2 && matches!(args[1].as_str(), "--version" | "-V") {
        println!("Aflyx compiler {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    if args.len() == 2 && matches!(args[1].as_str(), "--help" | "-h") {
        usage();
        return;
    }

    if args.len() != 3 {
        usage();
        process::exit(2);
    }

    #[derive(Clone, Copy)]
    enum Command {
        Expr,
        Check,
        Run,
        Verify,
        Vc,
    }
    let command = match args[1].as_str() {
        "expr" => Command::Expr,
        "check" => Command::Check,
        "run" => Command::Run,
        "verify" => Command::Verify,
        "vc" => Command::Vc,
        unknown => {
            usage();
            fail(format!("Comando desconocido: '{unknown}'"), 2);
        }
    };

    let path = Path::new(&args[2]);
    if path
        .extension()
        .is_none_or(|extension| extension != "aflyx")
    {
        fail(
            format!(
                "Extensión no válida para '{}': se requiere .aflyx",
                path.display()
            ),
            2,
        );
    }

    let source = fs::read_to_string(path)
        .unwrap_or_else(|error| fail(format!("No se pudo leer '{}': {error}", path.display()), 1));

    match command {
        Command::Expr => {
            let (expression, diagnostics) = parse_expression(&source);
            if !diagnostics.is_empty() {
                print_diagnostics(&source, &diagnostics);
                process::exit(1);
            }
            match expression {
                Some(ast) => println!("{ast:#?}"),
                None => fail("No se pudo construir el AST.", 1),
            }
        }
        Command::Check => match analyze_source(&source) {
            Ok(_) => println!("Aflyx: sintaxis, semántica, efectos, HIR, MIR y CFG válidos"),
            Err(diagnostics) => {
                print_diagnostics(&source, &diagnostics);
                process::exit(1);
            }
        },
        Command::Run => {
            let hir = match analyze_source(&source) {
                Ok(hir) => hir,
                Err(diagnostics) => {
                    print_diagnostics(&source, &diagnostics);
                    process::exit(1);
                }
            };
            let mir = match aflyx::mir::lower::lower(&hir) {
                Ok(mir) => mir,
                Err(errors) => fail(format!("No se pudo bajar a MIR: {errors:?}"), 1),
            };
            match aflyx::mir::execute::execute_detailed(
                &mir,
                "__aflyx_principal",
                Vec::new(),
                aflyx::mir::execute::ExecutionLimits::default(),
            ) {
                Ok(report) => {
                    if report.decimal_status != Default::default() {
                        println!("Estado decimal: {:?}", report.decimal_status);
                    }
                    if report.float_status != Default::default() {
                        println!("Estado IEEE-754: {:?}", report.float_status);
                    }
                    match report.value {
                        aflyx::mir::execute::RuntimeValue::Unit => {
                            println!("Ejecución completada correctamente.");
                        }
                        value => println!("Resultado: {value:?}"),
                    }
                }
                Err(error) => fail(error, 1),
            }
        }
        Command::Vc => {
            let hir = match analyze_source(&source) {
                Ok(hir) => hir,
                Err(diagnostics) => {
                    print_diagnostics(&source, &diagnostics);
                    process::exit(1);
                }
            };
            let mir = match aflyx::mir::lower::lower(&hir) {
                Ok(mir) => mir,
                Err(errors) => fail(format!("No se pudo bajar a MIR: {errors:?}"), 1),
            };
            let report = match aflyx::mir::vc::generate(&mir, 4096) {
                Ok(report) => report,
                Err(errors) => fail(format!("MIR inválida al generar VCs: {errors:?}"), 1),
            };
            if report.conditions.is_empty() {
                println!("No hay postcondiciones que generen VCs.");
            }
            for condition in &report.conditions {
                println!(
                    "VC GENERATED (not proven) {} retorno {:?} cláusula {} ({}..{}): {}",
                    condition.function,
                    condition.return_block,
                    condition.postcondition_index + 1,
                    condition.clause_span.start,
                    condition.clause_span.end,
                    condition.formula
                );
            }
            for incomplete in &report.incomplete_paths {
                println!(
                    "INCOMPLETE {} bloque {:?}: {:?}",
                    incomplete.function, incomplete.block, incomplete.reason
                );
            }
            if !report.incomplete_paths.is_empty() {
                process::exit(2);
            }
            println!("Generación completa; ninguna obligación ha sido demostrada.");
        }
        Command::Verify => {
            let hir = match analyze_source(&source) {
                Ok(hir) => hir,
                Err(diagnostics) => {
                    print_diagnostics(&source, &diagnostics);
                    process::exit(1);
                }
            };
            let mir = match aflyx::mir::lower::lower(&hir) {
                Ok(mir) => mir,
                Err(errors) => fail(format!("No se pudo bajar a MIR: {errors:?}"), 1),
            };
            let vc_report = match aflyx::mir::vc::generate(&mir, 4096) {
                Ok(report) => report,
                Err(errors) => fail(format!("MIR inválida al generar VCs: {errors:?}"), 1),
            };
            let mut report = verify_contracts(&hir);
            for obligation in &mut report.obligations {
                if obligation.kind != ContractObligationKind::Postcondition
                    || obligation.status != ContractStatus::Unknown
                {
                    continue;
                }
                let conditions = vc_report
                    .conditions
                    .iter()
                    .filter(|condition| {
                        condition.function == obligation.function
                            && condition.postcondition_index == obligation.clause_index
                    })
                    .collect::<Vec<_>>();
                let has_incomplete_path = vc_report
                    .incomplete_paths
                    .iter()
                    .any(|path| path.function == obligation.function);
                if !conditions.is_empty()
                    && !has_incomplete_path
                    && conditions.iter().all(|condition| {
                        aflyx::mir::vc::discharge_propositionally(condition, 10_000).status
                            == aflyx::mir::vc::VcProofStatus::Proven
                    })
                {
                    obligation.status = ContractStatus::Proven;
                    obligation.explanation = "Todas las VCs de retorno son tautologías de la abstracción proposicional conservadora; no se usó SMT aritmético.".into();
                }
            }
            if report.obligations.is_empty() {
                println!("No hay obligaciones de contrato.");
                return;
            }
            for obligation in &report.obligations {
                let kind = match obligation.kind {
                    ContractObligationKind::Postcondition => "postcondición",
                    ContractObligationKind::CallPrecondition => "precondición de llamada",
                };
                let caller = obligation
                    .caller
                    .as_ref()
                    .map(|caller| format!(" desde '{caller}'"))
                    .unwrap_or_default();
                println!(
                    "{} {} '{}'{} cláusula {} ({}..{}): {}",
                    contract_status_name(obligation.status),
                    kind,
                    obligation.function,
                    caller,
                    obligation.clause_index + 1,
                    obligation.span.start,
                    obligation.span.end,
                    obligation.explanation
                );
            }
            if report.obligations.iter().any(|obligation| {
                matches!(
                    obligation.status,
                    ContractStatus::Refuted | ContractStatus::Invalid
                )
            }) {
                process::exit(1);
            }
            if report
                .obligations
                .iter()
                .any(|obligation| obligation.status == ContractStatus::Unknown)
            {
                process::exit(2);
            }
            println!("Todas las obligaciones de contrato están PROVEN.");
        }
    }
}
