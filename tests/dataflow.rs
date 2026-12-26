use aflyx::{
    cfg::build_program,
    dataflow::{Definition, analyze, analyze_with_symbols},
    program::parse_program,
    symbols::{SymbolKind, resolve},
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

#[test]
fn symbol_aware_dataflow_keeps_shadowed_bindings_independent() {
    let source = concat!(
        "funcion mostrar(v: Entero64):\n",
        "    retornar\n",
        "principal:\n",
        "    let valor = 1\n",
        "    si verdadero:\n",
        "        let valor = 2\n",
        "        si verdadero:\n",
        "            let salida = mostrar(valor)\n",
        "    let salida_externa = mostrar(valor)\n",
    );
    let (program, errors) = parse_program(source);
    assert!(errors.is_empty(), "{errors:#?}");
    let resolution = resolve(&program);
    assert!(resolution.is_valid(), "{:#?}", resolution.diagnostics);

    let declarations: Vec<_> = resolution
        .symbols
        .iter()
        .filter(|symbol| symbol.name == "valor")
        .map(|symbol| symbol.id)
        .collect();
    assert_eq!(declarations.len(), 2);
    let outer = declarations[0];
    let inner = declarations[1];

    let cfg = build_program(&program)
        .into_iter()
        .find(|cfg| cfg.name == "principal")
        .unwrap();
    let analysis = analyze_with_symbols(&cfg, &resolution);

    let inner_use_block = cfg
        .blocks
        .iter()
        .find(|block| {
            block.statements.iter().any(|statement| {
                matches!(
                    statement,
                    aflyx::program::Statement::Let { name, .. } if name == "salida"
                )
            })
        })
        .unwrap();
    assert!(analysis.live_in[inner_use_block.id].contains(&inner));
    assert!(analysis.reaching_out[inner_use_block.id].contains_key(&inner));

    let outer_use_block = cfg
        .blocks
        .iter()
        .find(|block| {
            block.statements.iter().any(|statement| {
                matches!(
                    statement,
                    aflyx::program::Statement::Let { name, .. } if name == "salida_externa"
                )
            })
        })
        .unwrap();
    assert!(analysis.live_in[outer_use_block.id].contains(&outer));
    assert!(!analysis.live_in[outer_use_block.id].contains(&inner));
    assert!(analysis.initialized_in[outer_use_block.id].contains(&outer));
    assert!(!analysis.initialized_in[outer_use_block.id].contains(&inner));
}

#[test]
fn symbol_aware_dataflow_scopes_same_named_parameters_to_their_function() {
    let source = concat!(
        "funcion primero(valor: Entero64) -> Entero64:\n",
        "    retornar valor\n",
        "funcion segundo(valor: Entero64) -> Entero64:\n",
        "    retornar valor\n",
    );
    let (program, errors) = parse_program(source);
    assert!(errors.is_empty(), "{errors:#?}");
    let resolution = resolve(&program);
    assert!(resolution.is_valid(), "{:#?}", resolution.diagnostics);

    let first_function = resolution
        .symbols
        .iter()
        .find(|symbol| symbol.kind == SymbolKind::Function && symbol.name == "primero")
        .expect("first function SymbolId")
        .id;
    let second_function = resolution
        .symbols
        .iter()
        .find(|symbol| symbol.kind == SymbolKind::Function && symbol.name == "segundo")
        .expect("second function SymbolId")
        .id;
    let first = resolution.parameter_symbols(first_function);
    let second = resolution.parameter_symbols(second_function);
    assert_eq!(first.len(), 1);
    assert_eq!(second.len(), 1);
    assert_ne!(first[0], second[0]);
    assert_eq!(
        resolution
            .symbol(first[0])
            .and_then(|symbol| symbol.owner_symbol),
        Some(first_function)
    );
    assert_eq!(
        resolution
            .symbol(second[0])
            .and_then(|symbol| symbol.owner_symbol),
        Some(second_function)
    );

    let graphs = build_program(&program);
    let first_cfg = graphs.iter().find(|cfg| cfg.name == "primero").unwrap();
    let second_cfg = graphs.iter().find(|cfg| cfg.name == "segundo").unwrap();
    let first_flow = analyze_with_symbols(first_cfg, &resolution);
    let second_flow = analyze_with_symbols(second_cfg, &resolution);

    assert!(first_flow.initialized_in[first_cfg.entry].contains(&first[0]));
    assert!(!first_flow.initialized_in[first_cfg.entry].contains(&second[0]));
    assert!(second_flow.initialized_in[second_cfg.entry].contains(&second[0]));
    assert!(!second_flow.initialized_in[second_cfg.entry].contains(&first[0]));
}

#[test]
fn function_named_principal_does_not_leak_parameters_into_the_principal_block() {
    let source = concat!(
        "funcion principal(entrada: Entero64) -> Entero64:\n",
        "    retornar entrada\n",
        "principal:\n",
        "    var entrada: Entero64\n",
        "    let copia = entrada\n",
    );
    let (program, errors) = parse_program(source);
    assert!(errors.is_empty(), "{errors:#?}");
    let resolution = resolve(&program);
    assert!(resolution.is_valid(), "{:#?}", resolution.diagnostics);
    let principal_function = resolution
        .symbols
        .iter()
        .find(|symbol| symbol.kind == SymbolKind::Function && symbol.name == "principal")
        .expect("function SymbolId")
        .id;
    let parameter = resolution.parameter_symbols(principal_function)[0];
    let local = resolution
        .symbols
        .iter()
        .find(|symbol| symbol.name == "entrada" && symbol.kind == SymbolKind::Local)
        .unwrap()
        .id;
    let principal = build_program(&program)
        .into_iter()
        .find(|cfg| cfg.name == "principal" && cfg.parameters.is_empty())
        .unwrap();
    let analysis = analyze_with_symbols(&principal, &resolution);
    assert!(!analysis.initialized_in[principal.entry].contains(&parameter));
    assert!(!analysis.initialized_in[principal.entry].contains(&local));
}
