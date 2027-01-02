#![forbid(unsafe_code)]

use std::{collections::HashSet, env, fs, path::Path, process};

use aflyx::{
    Diagnostic,
    cfg::build_program,
    contracts::{ContractObligationKind, ContractStatus, verify_contracts},
    hir::lower_program_with_semantic_model_and_typeck,
    frontend::FrontendService,
    source::{FileId, SourceMap},
    semantic::analyze_with_results,
    symbols::resolve,
};

const USAGE: &str = "Aflyx compiler

Uso:
  aflyx --help
  aflyx --version
  aflyx format <archivo.aflyx>
  aflyx expr <archivo.aflyx>
  aflyx check <archivo.aflyx>
  aflyx run <archivo.aflyx>
  aflyx verify <archivo.aflyx>
  aflyx vc <archivo.aflyx>
  aflyx obj <archivo.aflyx> <linux-x86_64|android-aarch64:API> <salida.o>\n  aflyx build <archivo.aflyx> <linux-x86_64|android-aarch64:API> <salida>

Comandos:
  format Formatea un archivo válido y escribe el resultado en stdout.\n  expr   Analiza una expresión e imprime su AST.
  check  Valida sintaxis, semántica y representaciones intermedias.
  run    Ejecuta principal mediante el intérprete MIR seguro.
  verify Verifica contratos; UNKNOWN no se considera éxito.
  vc     Genera obligaciones MIR por ruta; no las demuestra.
  obj    Emite un objeto ELF64 del subconjunto nativo soportado.\n  build  Compila y enlaza un ejecutable con el Clang del target.

Los archivos fuente deben utilizar la extensión .aflyx.";

fn expand_tabs(text: &str) -> String {
    aflyx::source::SourceFile::expand_tabs(text, 4)
}

fn print_diagnostics(source: &str, diagnostics: &[Diagnostic]) {
    let source_file = aflyx::source::SourceFile::new("<input>", source);
    for diagnostic in diagnostics {
        let span = source_file.clamp_span(diagnostic.span);
        let Some(location) = source_file.location(span.start) else {
            continue;
        };
        let line = location.line;
        let line_text = source_file.line_text(line).unwrap_or("");
        let line_start = source_file.line_start(line).unwrap_or(0);
        let column = location.display_column;
        let marked = source_file
            .slice(span)
            .unwrap_or("")
            .split(['\n', '\r'])
            .next()
            .unwrap_or("");
        let underline_width = aflyx::source::SourceFile::display_width(
            marked,
            column.saturating_sub(1),
            4,
        )
        .max(1);
        let line_number_width = line.to_string().len();
        let underline = format!("^{}", "~".repeat(underline_width.saturating_sub(1)));

        if let Some(code) = diagnostic.code.as_deref() {
            eprintln!("error[{code}][{line}:{column}]: {}", diagnostic.message);
        } else {
            eprintln!("error[{line}:{column}]: {}", diagnostic.message);
        }
        eprintln!(" {:>line_number_width$} |", "");
        eprintln!("{line:>line_number_width$} | {}", expand_tabs(line_text));
        eprintln!(
            " {:>line_number_width$} | {}{}",
            "",
            " ".repeat(location.display_column.saturating_sub(1)),
            underline
        );
    }
}

fn print_frontend_diagnostics(
    frontend: &FrontendService,
    sources: &SourceMap,
    diagnostics: &[aflyx::diagnostics::SourceDiagnostic],
) {
    for diagnostic in diagnostics {
        if let Some(rendered) = frontend.render_diagnostic(diagnostic, sources) {
            eprintln!("{rendered}");
        }
    }
}

fn print_frontend_warnings(
    frontend: &FrontendService,
    sources: &SourceMap,
    diagnostics: &[aflyx::diagnostics::SourceDiagnostic],
) {
    let warnings: Vec<_> = diagnostics
        .iter()
        .filter(|diagnostic| {
            diagnostic.diagnostic.severity == aflyx::diagnostics::Severity::Warning
        })
        .cloned()
        .collect();
    print_frontend_diagnostics(frontend, sources, &warnings);
}

fn usage() {
    println!("{USAGE}");
}

fn fail(message: impl std::fmt::Display, code: i32) -> ! {
    eprintln!("{message}");
    process::exit(code);
}

struct AnalyzedProgram {
    typeck: aflyx::typeck::TypeckResults,
    hir: aflyx::hir::HirProgram,
    mir: aflyx::mir::MirProgram,
}

enum AnalysisError {
    Frontend(Vec<aflyx::diagnostics::SourceDiagnostic>),
    Semantic(Vec<Diagnostic>),
}

fn analyze_source(
    frontend: &FrontendService,
    sources: &SourceMap,
    file: FileId,
) -> Result<AnalyzedProgram, AnalysisError> {
    let parsed = frontend
        .parse_program_file(sources, file)
        .expect("source FileId was created by this frontend");
    print_frontend_warnings(frontend, sources, &parsed.diagnostics);
    let frontend_errors: Vec<_> = parsed
        .diagnostics
        .iter()
        .filter(|diagnostic| {
            diagnostic.diagnostic.severity == aflyx::diagnostics::Severity::Error
        })
        .cloned()
        .collect();
    if !frontend_errors.is_empty() {
        return Err(AnalysisError::Frontend(frontend_errors));
    }
    let program = parsed.program;

    let resolution = resolve(&program);
    let (semantic_model, mut diagnostics) = analyze_with_results(&program, &resolution);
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

    let (hir, typeck) = if diagnostics.is_empty() {
        match lower_program_with_semantic_model_and_typeck(&program, &semantic_model) {
            Ok((hir, typeck)) => (Some(hir), Some(typeck)),
            Err(hir_diagnostics) => {
                diagnostics.extend(hir_diagnostics);
                (None, None)
            }
        }
    } else {
        (None, None)
    };

    let mir = if diagnostics.is_empty() {
        if let (Some(hir), Some(typeck)) = (hir.as_ref(), typeck.as_ref()) {
            match aflyx::mir::lower::lower_with_typeck(hir, typeck, &semantic_model) {
                Ok(mir) => Some(mir),
                Err(mir_diagnostics) => {
                    diagnostics.extend(mir_diagnostics);
                    None
                }
            }
        } else {
            None
        }
    } else {
        None
    };

    if diagnostics.is_empty() {
        for graph in build_program(&program) {
            if let Err(errors) = graph.validate() {
                diagnostics.extend(errors.into_iter().map(|error| Diagnostic {
                    code: None,
                    message: format!("CFG inválido: {error:?}"),
                    span: aflyx::Span::new(0, 0),
                }));
            }
        }
    }

    if diagnostics.is_empty() {
        Ok(AnalyzedProgram {
            typeck: typeck.expect("validated TypeckResults must exist"),
            hir: hir.expect("validated HIR must exist"),
            mir: mir.expect("validated MIR must exist"),
        })
    } else {
        Err(AnalysisError::Semantic(diagnostics))
    }
}

fn analyze_or_exit(
    source: &str,
    frontend: &FrontendService,
    sources: &SourceMap,
    file: FileId,
) -> AnalyzedProgram {
    match analyze_source(frontend, sources, file) {
        Ok(analyzed) => analyzed,
        Err(AnalysisError::Frontend(diagnostics)) => {
            print_frontend_diagnostics(frontend, sources, &diagnostics);
            process::exit(1);
        }
        Err(AnalysisError::Semantic(diagnostics)) => {
            let mut bag = aflyx::diagnostics::SourceDiagnosticBag::new();
            for diagnostic in diagnostics {
                let code = diagnostic
                    .code
                    .clone()
                    .unwrap_or_else(|| {
                        aflyx::diagnostics::semantic_diagnostic_code(&diagnostic.message)
                            .to_owned()
                    });
                bag.push(aflyx::diagnostics::SourceDiagnostic::new(
                    file,
                    aflyx::diagnostics::StructuredDiagnostic::new(
                        code,
                        aflyx::diagnostics::Severity::Error,
                        diagnostic.message,
                        diagnostic.span,
                    ),
                ));
            }
            print_frontend_diagnostics(frontend, sources, &bag.into_sorted());
            process::exit(1);
        }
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

    if args.len() < 3 {
        usage();
        process::exit(2);
    }

    #[derive(Clone, Copy)]
    enum Command {
        Format,
        Expr,
        Check,
        Run,
        Verify,
        Vc,
        Obj,
        Build,
    }
    let command = match args[1].as_str() {
        "format" => Command::Format,
        "expr" => Command::Expr,
        "check" => Command::Check,
        "run" => Command::Run,
        "verify" => Command::Verify,
        "vc" => Command::Vc,
        "obj" => Command::Obj,
        "build" => Command::Build,
        unknown => {
            usage();
            fail(format!("Comando desconocido: '{unknown}'"), 2);
        }
    };

    let expected_args = if matches!(command, Command::Obj | Command::Build) {
        5
    } else {
        3
    };
    if args.len() != expected_args {
        usage();
        process::exit(2);
    }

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
    let frontend = FrontendService::new();
    let mut sources = frontend.new_source_map();
    let file = frontend
        .add_source(&mut sources, path.to_string_lossy().to_string(), source.clone())
        .unwrap_or_else(|| fail("No se pudo registrar el archivo fuente.", 1));

    match command {
        Command::Format => {
            let parsed = frontend.parse_program_file(&sources, file).expect("source exists");
            print_frontend_warnings(&frontend, &sources, &parsed.diagnostics);
            let errors: Vec<_> = parsed
                .diagnostics
                .iter()
                .filter(|diagnostic| {
                    diagnostic.diagnostic.severity == aflyx::diagnostics::Severity::Error
                })
                .cloned()
                .collect();
            if !errors.is_empty() {
                print_frontend_diagnostics(&frontend, &sources, &errors);
                process::exit(1);
            }
            match frontend
                .format_parsed_file(&sources, file, &parsed)
                .expect("source exists") {
                Ok(formatted) => print!("{formatted}"),
                Err(diagnostics) => {
                    print_frontend_diagnostics(&frontend, &sources, &diagnostics);
                    process::exit(1);
                }
            }
        },
        Command::Expr => {
            let parsed = frontend
                .parse_expression_file(&sources, file)
                .expect("source FileId was created by this frontend");
            print_frontend_warnings(&frontend, &sources, &parsed.diagnostics);
            let errors: Vec<_> = parsed
                .diagnostics
                .iter()
                .filter(|diagnostic| {
                    diagnostic.diagnostic.severity == aflyx::diagnostics::Severity::Error
                })
                .cloned()
                .collect();
            if !errors.is_empty() {
                print_frontend_diagnostics(&frontend, &sources, &errors);
                process::exit(1);
            }
            match parsed.expression {
                Some(ast) => println!("{ast:#?}"),
                None => fail("No se pudo construir el AST.", 1),
            }
        }
        Command::Check => {
            let analyzed = analyze_or_exit(&source, &frontend, &sources, file);
            println!(
                "Aflyx: sintaxis, semántica, TypeckResults ({} expresiones), HIR, MIR y CFG válidos",
                analyzed.typeck.expression_count()
            );
        },
        Command::Run => {
            let analyzed = analyze_or_exit(&source, &frontend, &sources, file);
            match aflyx::mir::execute::execute_detailed(
                &analyzed.mir,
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
            let analyzed = analyze_or_exit(&source, &frontend, &sources, file);
            let report = match aflyx::mir::vc::generate(&analyzed.mir, 4096) {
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
        Command::Obj => {
            let analyzed = analyze_or_exit(&source, &frontend, &sources, file);
            let target = if args[3] == "linux-x86_64" {
                aflyx::backend::target::TargetSpec::linux_x86_64()
            } else if let Some(api) = args[3].strip_prefix("android-aarch64:") {
                let api_level = api
                    .parse::<u32>()
                    .unwrap_or_else(|_| fail("API Android inválida; usa android-aarch64:28", 2));
                aflyx::backend::target::TargetSpec::android_aarch64(api_level)
                    .unwrap_or_else(|error| fail(error, 2))
            } else {
                fail(
                    "Target no soportado; usa linux-x86_64 o android-aarch64:API",
                    2,
                );
            };
            let object = aflyx::backend::object_writer::compile_mir_object(&analyzed.mir, &target)
                .unwrap_or_else(|error| {
                    fail(format!("No se pudo generar objeto nativo: {error:?}"), 1)
                });
            let output = Path::new(&args[4]);
            if output == path {
                fail("La salida .o no puede sobrescribir el archivo fuente.", 2);
            }
            if output.extension().is_none_or(|extension| extension != "o") {
                fail("El archivo de salida debe usar la extensión .o.", 2);
            }
            fs::write(output, object.bytes).unwrap_or_else(|error| {
                fail(
                    format!("No se pudo escribir '{}': {error}", output.display()),
                    1,
                )
            });
            println!(
                "Objeto ELF64 generado: {} ({})",
                output.display(),
                target.triple
            );
        }
        Command::Build => {
            let analyzed = analyze_or_exit(&source, &frontend, &sources, file);
            let target = if args[3] == "linux-x86_64" {
                aflyx::backend::target::TargetSpec::linux_x86_64()
            } else if let Some(api) = args[3].strip_prefix("android-aarch64:") {
                let api_level = api
                    .parse::<u32>()
                    .unwrap_or_else(|_| fail("API Android inválida; usa android-aarch64:28", 2));
                aflyx::backend::target::TargetSpec::android_aarch64(api_level)
                    .unwrap_or_else(|error| fail(error, 2))
            } else {
                fail(
                    "Target no soportado; usa linux-x86_64 o android-aarch64:API",
                    2,
                );
            };
            let output = Path::new(&args[4]);
            if output == path {
                fail("La salida no puede sobrescribir el archivo fuente.", 2);
            }
            aflyx::backend::object_writer::compile_mir_executable(&analyzed.mir, &target, output)
                .unwrap_or_else(|error| {
                    fail(
                        format!("No se pudo compilar/enlazar el ejecutable: {error:?}"),
                        1,
                    )
                });
            println!(
                "Ejecutable ELF generado: {} ({})",
                output.display(),
                target.triple
            );
        }
        Command::Verify => {
            let analyzed = analyze_or_exit(&source, &frontend, &sources, file);
            let vc_report = match aflyx::mir::vc::generate(&analyzed.mir, 4096) {
                Ok(report) => report,
                Err(errors) => fail(format!("MIR inválida al generar VCs: {errors:?}"), 1),
            };
            let mut report = verify_contracts(&analyzed.hir);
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
