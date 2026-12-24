use aflyx::{
    cfg::{Terminator, build_program},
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
    match term {
        Terminator::Jump(target) => vec![*target],
        Terminator::Branch {
            then_block,
            else_block,
            ..
        } => vec![*then_block, *else_block],
        Terminator::Open | Terminator::Return(_) | Terminator::Stop | Terminator::Unreachable => {
            Vec::new()
        },
    }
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
        "principal:\n    mientras verdadero:\\n        mientras falso:\\n            si verdadero:\\n                romper\\n            sino:\\n                continuar\\n",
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
