use aflyx::{
    cfg::build_program,
    dataflow::{Definition, analyze},
    program::parse_program,
};

fn graph(source: &str) -> aflyx::cfg::ControlFlowGraph {
    let (program, errors) = parse_program(source);
    assert!(errors.is_empty(), "{errors:#?}");
    build_program(&program).into_iter().next().unwrap()
}

#[test]
fn parameters_are_initially_initialized_and_seed_reaching_definitions() {
    let cfg = graph("funcion doble(x: Entero64) -> Entero64:\n    retornar x\n");
    assert_eq!(cfg.parameters, vec!["x"]);
    let result = analyze(&cfg);
    assert!(result.initialized_in[cfg.entry].contains("x"));
    assert_eq!(
        result.reaching_in[cfg.entry]["x"],
        [Definition::Parameter(0)].into_iter().collect()
    );
}

#[test]
fn computes_liveness_across_basic_blocks() {
    let cfg = graph(
        "principal:\n    var total = 0\n    mientras total < 3:\n        total = total + 1\n    let copia = total\n",
    );
    let result = analyze(&cfg);
    let loop_condition = match cfg.blocks[cfg.entry].terminator {
        aflyx::cfg::Terminator::Jump(target) => target,
        ref other => panic!("expected jump, got {other:?}"),
    };
    assert!(result.live_in[loop_condition].contains("total"));
    assert!(result.live_out[loop_condition].contains("total"));
}

#[test]
fn reaching_definitions_keep_both_sides_of_a_branch() {
    let cfg = graph(
        "principal:\n    var total = 0\n    si verdadero:\n        total = 1\n    sino:\n        total = 2\n    let final = total\n",
    );
    let result = analyze(&cfg);
    let join = cfg
        .blocks
        .iter()
        .find(|block| {
            block.statements.iter().any(|statement| {
                matches!(
                    statement,
                    aflyx::program::Statement::Let { name, .. } if name == "final"
                )
            })
        })
        .unwrap();
    let definitions = &result.reaching_in[join.id]["total"];
    assert_eq!(definitions.len(), 2);
    assert!(
        definitions
            .iter()
            .all(|definition| matches!(definition, Definition::Statement { .. }))
    );
}

#[test]
fn definite_initialization_uses_intersection_at_control_flow_joins() {
    let cfg = graph(
        "principal:\n    si verdadero:\n        let solo_izquierda = 1\n    sino:\n        let solo_derecha = 2\n    let final = 3\n",
    );
    let result = analyze(&cfg);
    let join = cfg
        .blocks
        .iter()
        .find(|block| {
            block.statements.iter().any(|statement| {
                matches!(
                    statement,
                    aflyx::program::Statement::Let { name, .. } if name == "final"
                )
            })
        })
        .unwrap();
    assert!(!result.initialized_in[join.id].contains("solo_izquierda"));
    assert!(!result.initialized_in[join.id].contains("solo_derecha"));
    assert!(result.initialized_in[join.id].is_empty());
}

#[test]
fn reaching_definitions_kill_earlier_assignments_in_the_same_block() {
    let cfg = graph("principal:\n    var contador = 0\n    contador = 1\n");
    let result = analyze(&cfg);
    let definitions = &result.reaching_out[cfg.entry]["contador"];
    assert_eq!(definitions.len(), 1);
    assert_eq!(
        definitions.iter().next(),
        Some(&Definition::Statement {
            block: cfg.entry,
            index: 1,
        })
    );
}

#[test]
fn loop_back_edges_converge_for_liveness_and_reaching_definitions() {
    let cfg = graph(
        "principal:\n    var contador = 0\n    mientras contador < 4:\n        contador = contador + 1\n",
    );
    let result = analyze(&cfg);
    assert!(result.live_in.iter().any(|set| set.contains("contador")));
    assert!(
        result
            .reaching_out
            .iter()
            .flatten()
            .any(|(name, defs)| { name == "contador" && !defs.is_empty() })
    );
}
