use aflyx::{
    cfg::{CfgValidationError, Terminator, build_program},
    parser::parse_expression,
    program::{Statement, parse_program},
};

fn graph(source: &str) -> aflyx::cfg::ControlFlowGraph {
    let (program, parse_errors) = parse_program(source);
    assert!(parse_errors.is_empty(), "{parse_errors:#?}");
    let graphs = build_program(&program);
    assert_eq!(graphs.len(), 1);
    graphs.into_iter().next().unwrap()
}

fn successors(term: &Terminator) -> Vec<usize> {
    term.successors()
}

#[test]
fn lowers_linear_body_to_entry_and_exit() {
    let cfg = graph("principal:\n    let valor = 7\n");
    assert_eq!(cfg.entry, 0);
    assert_eq!(cfg.exit, 1);
    assert_eq!(cfg.blocks[cfg.entry].statements.len(), 1);
    assert_eq!(cfg.blocks[cfg.entry].terminator, Terminator::Jump(cfg.exit));
    assert_eq!(cfg.blocks[cfg.exit].terminator, Terminator::Stop);
}

#[test]
fn lowers_return_as_terminal_block() {
    let cfg = graph("funcion valor() -> Entero64:\n    retornar 7\n");
    assert!(matches!(
        cfg.blocks[cfg.entry].terminator,
        Terminator::Return(Some(_))
    ));
}

#[test]
fn lowers_if_else_to_branch_and_join() {
    let cfg = graph(
        "principal:\n    si verdadero:\n        let a = 1\n    sino:\n        let b = 2\n    let c = 3\n",
    );
    let Terminator::Branch {
        then_block,
        else_block,
        ..
    } = cfg.blocks[cfg.entry].terminator.clone()
    else {
        panic!("entry must branch");
    };
    assert_ne!(then_block, else_block);
    assert!(matches!(
        cfg.blocks[then_block].terminator.clone(),
        Terminator::Jump(_)
    ));
    assert!(matches!(
        cfg.blocks[else_block].terminator.clone(),
        Terminator::Jump(_)
    ));
    assert_eq!(cfg.blocks.len(), 5);
}

#[test]
fn lowers_while_with_back_edge_and_exit() {
    let cfg = graph("principal:\n    mientras verdadero:\n        let x = 1\n");
    let Terminator::Jump(condition) = cfg.blocks[cfg.entry].terminator else {
        panic!("entry must jump to loop condition");
    };
    let Terminator::Branch {
        then_block,
        else_block,
        ..
    } = cfg.blocks[condition].terminator.clone()
    else {
        panic!("loop condition must branch");
    };
    assert_eq!(
        cfg.blocks[then_block].terminator,
        Terminator::Jump(condition)
    );
    assert_eq!(else_block, 4);
}

#[test]
fn lowers_break_and_continue_to_their_loop_targets() {
    let cfg = graph(
        "principal:\n    mientras verdadero:\n        si verdadero:\n            romper\n        sino:\n            continuar\n",
    );
    let Terminator::Jump(condition) = cfg.blocks[cfg.entry].terminator else {
        panic!();
    };
    let Terminator::Branch {
        then_block,
        else_block: loop_exit,
        ..
    } = cfg.blocks[condition].terminator
    else {
        panic!();
    };
    let Terminator::Branch {
        then_block: break_block,
        else_block: continue_block,
        ..
    } = cfg.blocks[then_block].terminator.clone()
    else {
        panic!();
    };
    assert_eq!(
        cfg.blocks[break_block].terminator,
        Terminator::Jump(loop_exit)
    );
    assert_eq!(
        cfg.blocks[continue_block].terminator,
        Terminator::Jump(condition)
    );
}

#[test]
fn every_block_has_a_final_terminator_and_valid_successors() {
    let cfg = graph(
        "funcion f(x: Booleano) -> Entero64:\n    si x:\n        retornar 1\n    sino si falso:\n        retornar 2\n    mientras x:\n        continuar\n    retornar 3\n",
    );
    for block in &cfg.blocks {
        assert!(!matches!(block.terminator, Terminator::Open));
        for successor in successors(&block.terminator) {
            assert!(
                successor < cfg.blocks.len(),
                "invalid edge {} -> {successor}",
                block.id
            );
        }
    }
}

#[test]
fn preserves_source_statements_in_basic_blocks() {
    let cfg = graph("principal:\n    var contador = 0\n    contador = contador + 1\n");
    assert!(matches!(
        cfg.blocks[cfg.entry].statements[0],
        Statement::Let { .. }
    ));
    assert!(matches!(
        cfg.blocks[cfg.entry].statements[1],
        Statement::Assign { .. }
    ));
}

#[test]
fn expression_parser_is_independent_of_cfg_lowering() {
    let (expr, errors) = parse_expression("1 + 2");
    assert!(errors.is_empty());
    assert!(expr.is_some());
}

#[test]
fn does_not_connect_fully_terminated_if_to_following_statement() {
    let cfg = graph(
        "funcion valor(x: Booleano) -> Entero64:\n    si x:\n        retornar 1\n    sino:\n        retornar 2\n    retornar 3\n",
    );
    let entry = &cfg.blocks[cfg.entry];
    let Terminator::Branch {
        then_block,
        else_block,
        ..
    } = entry.terminator
    else {
        panic!("expected conditional");
    };
    assert!(matches!(
        cfg.blocks[then_block].terminator.clone(),
        Terminator::Return(Some(_))
    ));
    assert!(matches!(
        cfg.blocks[else_block].terminator,
        Terminator::Return(Some(_))
    ));
    assert!(matches!(cfg.blocks[cfg.exit].terminator, Terminator::Stop));
    assert!(
        cfg.blocks
            .iter()
            .any(|b| matches!(b.terminator, Terminator::Unreachable))
    );
}

#[test]
fn nested_loops_use_the_innermost_break_and_continue_targets() {
    let cfg = graph(
        r#"principal:
    mientras verdadero:
        mientras falso:
            si verdadero:
                romper
            sino:
                continuar
"#,
    );
    let outer_condition = match cfg.blocks[cfg.entry].terminator {
        Terminator::Jump(target) => target,
        ref other => panic!("expected outer jump, got {other:?}"),
    };
    let outer_body = match cfg.blocks[outer_condition].terminator {
        Terminator::Branch { then_block, .. } => then_block,
        ref other => panic!("expected outer branch, got {other:?}"),
    };
    let inner_condition = match cfg.blocks[outer_body].terminator {
        Terminator::Jump(target) => target,
        ref other => panic!("expected inner jump, got {other:?}"),
    };
    let inner_body = match cfg.blocks[inner_condition].terminator {
        Terminator::Branch { then_block, .. } => then_block,
        ref other => panic!("expected inner branch, got {other:?}"),
    };
    let inner_exit = match cfg.blocks[inner_condition].terminator {
        Terminator::Branch { else_block, .. } => else_block,
        _ => unreachable!(),
    };
    let (break_block, continue_block) = match cfg.blocks[inner_body].terminator {
        Terminator::Branch {
            then_block,
            else_block,
            ..
        } => (then_block, else_block),
        ref other => panic!("expected if branch, got {other:?}"),
    };
    assert_eq!(
        cfg.blocks[break_block].terminator,
        Terminator::Jump(inner_exit)
    );
    assert_eq!(
        cfg.blocks[continue_block].terminator,
        Terminator::Jump(inner_condition)
    );
}

#[test]
fn computes_predecessors_and_successors_for_a_diamond() {
    let cfg = graph(
        "principal:\n    si verdadero:\n        let a = 1\n    sino:\n        let b = 2\n    let c = 3\n",
    );
    let entry = cfg.entry;
    let Terminator::Branch {
        then_block,
        else_block,
        ..
    } = cfg.blocks[entry].terminator
    else {
        panic!("expected entry branch");
    };
    let join = match cfg.blocks[then_block].terminator {
        Terminator::Jump(target) => target,
        _ => panic!("expected then edge to join"),
    };
    assert_eq!(
        successors(&cfg.blocks[entry].terminator),
        vec![then_block, else_block]
    );
    let pred = cfg.predecessors();
    assert_eq!(pred[then_block], vec![entry]);
    assert_eq!(pred[else_block], vec![entry]);
    assert_eq!(pred[join], vec![then_block, else_block]);
    assert_eq!(pred[cfg.exit], vec![join]);
}

#[test]
fn computes_reachability_and_excludes_exit_after_full_return() {
    let cfg = graph(
        "funcion valor(x: Booleano) -> Entero64:\n    si x:\n        retornar 1\n    sino:\n        retornar 2\n",
    );
    let reachable = cfg.reachable_blocks();
    assert!(reachable[cfg.entry]);
    assert!(reachable.iter().any(|value| !value));
    assert!(!reachable[cfg.exit]);
}

#[test]
fn computes_dominators_for_a_diamond() {
    let cfg = graph(
        "principal:\n    si verdadero:\n        let a = 1\n    sino:\n        let b = 2\n    let c = 3\n",
    );
    let dom = cfg.dominators();
    let Terminator::Branch {
        then_block,
        else_block,
        ..
    } = cfg.blocks[cfg.entry].terminator
    else {
        panic!("expected branch");
    };
    let join = match cfg.blocks[then_block].terminator {
        Terminator::Jump(target) => target,
        _ => panic!("expected join"),
    };
    assert!(dom[then_block][cfg.entry]);
    assert!(dom[else_block][cfg.entry]);
    assert!(dom[join][cfg.entry] && dom[join][join]);
    assert!(!dom[join][then_block] && !dom[join][else_block]);
    assert!(dom[cfg.exit][join]);
}

#[test]
fn computes_loop_dominators_with_back_edge() {
    let cfg = graph("principal:\n    mientras verdadero:\n        continuar\n");
    let dom = cfg.dominators();
    let condition = match cfg.blocks[cfg.entry].terminator {
        Terminator::Jump(target) => target,
        _ => panic!("expected entry jump"),
    };
    let body = match cfg.blocks[condition].terminator {
        Terminator::Branch { then_block, .. } => then_block,
        _ => panic!("expected loop branch"),
    };
    assert!(dom[condition][cfg.entry]);
    assert!(dom[body][condition] && dom[body][body]);
}

#[test]
fn validates_cfg_and_reports_invalid_edges_and_open_blocks() {
    let mut cfg = graph("principal:\n    retornar\n");
    cfg.blocks[cfg.entry].terminator = Terminator::Jump(usize::MAX);
    cfg.blocks[cfg.exit].terminator = Terminator::Open;
    let errors = cfg.validate().unwrap_err();
    assert!(errors.contains(&CfgValidationError::InvalidSuccessor {
        from: cfg.entry,
        to: usize::MAX
    }));
    assert!(errors.contains(&CfgValidationError::OpenTerminator(cfg.exit)));
}

#[test]
fn rejects_stop_terminators_outside_the_exit_block() {
    let mut cfg = graph("principal:\n    let valor = 1\n");
    cfg.blocks[cfg.entry].terminator = Terminator::Stop;
    let errors = cfg.validate().unwrap_err();
    assert!(errors.contains(&CfgValidationError::StopOutsideExit(cfg.entry)));
}

#[test]
fn requires_the_exit_block_to_have_a_stop_terminator() {
    let mut cfg = graph("principal:\n    let valor = 1\n");
    cfg.blocks[cfg.exit].terminator = Terminator::Jump(cfg.entry);
    let errors = cfg.validate().unwrap_err();
    assert!(errors.contains(&CfgValidationError::ExitTerminatorNotStop(cfg.exit)));
}

#[test]
fn rejects_entry_exit_aliasing_and_back_edges_into_entry() {
    let mut aliased = graph("principal:\n    let valor = 1\n");
    aliased.exit = aliased.entry;
    assert!(
        aliased
            .validate()
            .unwrap_err()
            .contains(&CfgValidationError::EntryEqualsExit(aliased.entry))
    );

    let mut back_edge = graph("principal:\n    let valor = 1\n");
    back_edge.blocks[back_edge.exit].terminator = Terminator::Jump(back_edge.entry);
    let errors = back_edge.validate().unwrap_err();
    assert!(errors.contains(&CfgValidationError::EntryHasPredecessors(back_edge.entry)));
}
