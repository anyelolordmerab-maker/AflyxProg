use aflyx::{
    contracts::{ContractObligationKind, ContractStatus, verify_contracts},
    hir::lower_program,
    program::parse_program,
    symbols::resolve,
};

fn lower(source: &str) -> aflyx::hir::HirProgram {
    let (program, parse_errors) = parse_program(source);
    assert!(parse_errors.is_empty(), "parser: {parse_errors:#?}");
    let resolution = resolve(&program);
    lower_program(&program, &resolution).expect("HIR must be valid")
}

#[test]
fn postcondition_identity_is_proven_by_result_substitution() {
    let hir = lower(concat!(
        "funcion identidad(x: Entero64) -> Entero64:\n",
        "    garantiza resultado == x\n",
        "    retornar x\n",
        "principal:\n",
        "    let salida = identidad(5)\n",
    ));
    let report = verify_contracts(&hir);
    assert!(report.valid_hir);
    assert_eq!(report.obligations.len(), 1);
    assert_eq!(
        report.obligations[0].kind,
        ContractObligationKind::Postcondition
    );
    assert_eq!(report.obligations[0].status, ContractStatus::Proven);
    assert!(report.all_proven());
}

#[test]
fn false_postcondition_is_refuted_for_direct_return() {
    let hir = lower(concat!(
        "funcion identidad(x: Entero64) -> Entero64:\n",
        "    garantiza resultado > x\n",
        "    retornar x\n",
    ));
    let report = verify_contracts(&hir);
    assert_eq!(report.obligations.len(), 1);
    assert_eq!(report.obligations[0].status, ContractStatus::Refuted);
    assert!(!report.all_proven());
}

#[test]
fn principal_call_preconditions_are_checked_with_constant_arguments() {
    let hir = lower(concat!(
        "funcion positivo(x: Entero64) -> Entero64:\n",
        "    requiere x > 0\n",
        "    retornar x\n",
        "principal:\n",
        "    let correcto = positivo(2)\n",
        "    let incorrecto = positivo(0)\n",
    ));
    let report = verify_contracts(&hir);
    assert!(report.valid_hir);
    let statuses: Vec<_> = report
        .obligations
        .iter()
        .filter(|obligation| obligation.kind == ContractObligationKind::CallPrecondition)
        .map(|obligation| obligation.status)
        .collect();
    assert_eq!(
        statuses,
        vec![ContractStatus::Proven, ContractStatus::Refuted]
    );
}

#[test]
fn guarded_or_symbolic_call_preconditions_remain_unknown() {
    let hir = lower(concat!(
        "funcion positivo(x: Entero64) -> Entero64:\n",
        "    requiere x > 0\n",
        "    retornar x\n",
        "funcion llamador(x: Entero64) -> Entero64:\n",
        "    si x > 0:\n",
        "        retornar positivo(0)\n",
        "    retornar positivo(x)\n",
    ));
    let report = verify_contracts(&hir);
    assert!(report.valid_hir);
    let statuses: Vec<_> = report
        .obligations
        .iter()
        .filter(|obligation| obligation.kind == ContractObligationKind::CallPrecondition)
        .map(|obligation| obligation.status)
        .collect();
    assert_eq!(
        statuses,
        vec![ContractStatus::Unknown, ContractStatus::Unknown]
    );
}

#[test]
fn affine_return_comparison_proves_simple_increment_postcondition() {
    let hir = lower(concat!(
        "funcion incrementar(x: Entero64) -> Entero64:\n",
        "    requiere x < 9223372036854775807\n",
        "    garantiza resultado > x\n",
        "    retornar x + 1\n",
        "funcion decrementar(x: Entero64) -> Entero64:\n",
        "    requiere x >= -9223372036854775807\n",
        "    garantiza resultado < x\n",
        "    retornar x - 1\n",
    ));
    let report = verify_contracts(&hir);
    assert!(report.valid_hir);
    assert_eq!(report.obligations.len(), 2);
    assert!(
        report
            .obligations
            .iter()
            .all(|obligation| obligation.status == ContractStatus::Proven)
    );
}

#[test]
fn affine_return_without_overflow_precondition_remains_unknown() {
    let hir = lower(concat!(
        "funcion incrementar(x: Entero64) -> Entero64:\n",
        "    garantiza resultado > x\n",
        "    retornar x + 1\n",
    ));
    let report = verify_contracts(&hir);
    assert_eq!(report.obligations.len(), 1);
    assert_eq!(report.obligations[0].status, ContractStatus::Unknown);
}


#[test]
fn relational_contracts_prove_difference_constraints_and_safe_returns() {
    let hir = lower(concat!(
        "funcion diferencia(x: Entero64, y: Entero64) -> Entero64:\n",
        "    requiere x >= y\n",
        "    requiere x - y <= 9223372036854775807\n",
        "    garantiza resultado >= 0\n",
        "    retornar x - y\n",
    ));
    let report = verify_contracts(&hir);
    assert_eq!(report.obligations.len(), 1);
    assert_eq!(report.obligations[0].status, ContractStatus::Proven);
}

#[test]
fn relational_contracts_prove_increment_against_another_parameter() {
    let hir = lower(concat!(
        "funcion incrementar_mayor(x: Entero64, y: Entero64) -> Entero64:\n",
        "    requiere x > y\n",
        "    requiere x < 9223372036854775807\n",
        "    garantiza resultado > y\n",
        "    retornar x + 1\n",
    ));
    let report = verify_contracts(&hir);
    assert_eq!(report.obligations.len(), 1);
    assert_eq!(report.obligations[0].status, ContractStatus::Proven);
}
