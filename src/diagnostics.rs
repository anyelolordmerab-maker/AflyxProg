//! Structured diagnostics layered over the legacy compiler diagnostic API.
//!
//! The legacy `Diagnostic` remains the compact phase-local carrier and now
//! transports an optional stable code while frontend stages migrate to severities, secondary labels,
//! notes, and machine-applicable suggestions.

use crate::{
    Diagnostic as LegacyDiagnostic,
    Span,
    source::{FileId, FileSpan, SourceFile, SourceMap},
};

pub(crate) fn lexer_diagnostic_code(message: &str) -> &'static str {
    if message.contains("identificador") && message.contains("tamaño máximo") {
        "LEX0002"
    } else if message.contains("tamaño máximo") {
        "LEX0003"
    } else if message.contains("número máximo de tokens")
        || message.contains("cantidad máxima de tokens")
    {
        "LEX0005"
    } else if message.contains("Comentario de bloque sin cerrar") {
        "LEX0010"
    } else if message.contains("anidamiento de comentarios") {
        "LEX0011"
    } else if message.contains("Literal entero sin dígitos") {
        "LEX0020"
    } else if message.contains("Separadores numéricos mal colocados") {
        "LEX0021"
    } else if message.contains("Exponente numérico sin dígitos") {
        "LEX0022"
    } else if message.contains("Dígito o separador no válido") {
        "LEX0023"
    } else if message.contains("Sufijo decimal no válido") {
        "LEX0024"
    } else if message.contains("Cadena sin cerrar") {
        "LEX0030"
    } else if message.contains("Salto de línea dentro de una cadena") {
        "LEX0031"
    } else if message.contains("Escape incompleto") {
        "LEX0032"
    } else if message.contains("Escape Unicode inválido") {
        "LEX0033"
    } else if message.contains("no representa un escalar Unicode válido") {
        "LEX0034"
    } else if message.contains("Escape no reconocido") {
        "LEX0035"
    } else if message.contains("control")
        || message.contains("invisible")
        || message.contains("bidireccional")
    {
        "LEX0040"
    } else if message.contains("Espacio Unicode") {
        "LEX0041"
    } else {
        "LEX0001"
    }
}

pub(crate) fn layout_diagnostic_code(message: &str) -> &'static str {
    if message.contains("Dedent inesperado") {
        "LAY0001"
    } else if message.contains("primer elemento del archivo") {
        "LAY0002"
    } else if message.contains("tabulaciones") {
        "LAY0003"
    } else if message.contains("Nivel de indentación inconsistente") {
        "LAY0004"
    } else {
        "LAY0099"
    }
}

pub fn diagnostic_help(code: &str) -> Option<&'static str> {
    match code {
        "LEX0030" => Some("Cierra la cadena con una comilla doble."),
        "LEX0031" => Some("Usa el escape \\n para representar un salto de línea dentro de una cadena."),
        "LEX0032" => Some("Completa el escape o elimina la barra inversa final."),
        "LEX0033" => Some("Usa la forma \\u{...} con entre uno y seis dígitos hexadecimales."),
        "LAY0003" => Some("Sustituye los tabuladores de indentación por espacios ASCII."),
        "LAY0004" => Some("Alinea este bloque con uno de los niveles de indentación existentes."),
        "PAR0004" => Some("Añade una expresión válida en la posición indicada."),
        "PAR0008" => Some("Comprueba las claves y los valores permitidos por la política numerico."),
        "PAR0009" => Some("Usa identificadores separados por puntos y sin segmentos vacíos."),
        "FMT0002" => Some("Vuelve a analizar el archivo con el mismo FileId y buffer de fuente."),
        "FMT0003" => Some("Conserva el tipo y la grafía de cada token al aplicar el formato."),
        "SYN0001" => Some("Genera los tokens desde el lexer asociado al mismo buffer UTF-8."),
        "SYN0002" => Some("Incluye exactamente un token EOF de ancho cero al final del stream."),
        "SYN0003" => Some("Reduce los errores de construcción o aumenta el presupuesto de diagnóstico."),
        "SEM0001" => Some("Comprueba la grafía del nombre y declara o importa el símbolo antes de usarlo."),
        "FLOW0001" => Some("Asigna un valor en todos los caminos antes de leer la variable."),
        "EFF0001" => Some(
            "Declara la capacidad requerida en la función llamadora o elimina el efecto innecesario.",
        ),
        "TYP0001" => Some(
            "Alinea los tipos de la expresión con la anotación o convierte el valor explícitamente.",
        ),
        "TYP0002" => Some("Añade una anotación de tipo de retorno para resolver la inferencia."),
        "NUM0001" => Some("Comprueba los límites numéricos y protege las operaciones parciales."),
        _ => None,
    }
}

pub fn semantic_diagnostic_code(message: &str) -> &'static str {
    let normalized = message.to_lowercase();
    if normalized.contains("nombre no definido") || normalized.contains("función no definida") {
        "SEM0001"
    } else if normalized.contains("se utiliza antes de estar inicializada")
        || normalized.contains("no está inicializada")
    {
        "FLOW0001"
    } else if normalized.contains("falta la capacidad") || normalized.contains("efecto") {
        "EFF0001"
    } else if normalized.contains("no se pudo inferir") || normalized.contains("tipo de retorno") {
        "TYP0002"
    } else if normalized.contains("tipo incompatible")
        || normalized.contains("tipos incompatibles")
        || normalized.contains("se esperaba el tipo")
    {
        "TYP0001"
    } else if normalized.contains("overflow")
        || normalized.contains("desbordamiento")
        || normalized.contains("división por cero")
    {
        "NUM0001"
    } else {
        "SEM0099"
    }
}

pub(crate) fn parser_diagnostic_code(message: &str) -> &'static str {
    if message.contains("profundidad máxima") {
        "PAR0002"
    } else if message.contains("comparaciones no se pueden encadenar") {
        "PAR0003"
    } else if message.contains("Se esperaba una expresión") {
        "PAR0004"
    } else if message.contains("contrato")
        || message.contains("cláusulas 'requiere'")
        || message.contains("garantiza")
    {
        "PAR0007"
    } else if message.contains("política numérica")
        || message.contains("clave numérica")
        || message.contains("Rango numérico")
        || message.contains("cláusula 'numerico'")
    {
        "PAR0008"
    } else if message.contains("nombre del módulo")
        || message.contains("declaración de módulo")
        || message.contains("segmento identificador en el nombre del módulo")
    {
        "PAR0009"
    } else if message.contains("función")
        || message.contains("Parámetro")
        || message.contains("parámetro")
        || message.contains("cabecera")
        || message.contains("nombre de efecto")
        || message.contains("cláusula de efectos")
        || message.contains("tipo del parámetro")
        || message.contains("tipo de retorno")
        || message.contains("después del nombre")
        || message == "Se esperaba ',' o ')'"
        || message.contains("cláusula 'necesita'")
        || message.contains("cláusula 'falla'")
    {
        "PAR0006"
    } else if message.contains("principal")
        || message.contains("Sentencia no reconocida")
        || message.contains("no admite argumentos")
    {
        "PAR0010"
    } else if message.contains("Declaración")
        || message.contains("Anotación")
        || message.contains("inicializador")
        || message.contains("identificador")
        || message.contains("sentencia")
        || message.contains("tipo")
    {
        "PAR0005"
    } else if message.starts_with("Se esperaba") || message.starts_with("Falta ") {
        "PAR0001"
    } else if message.contains("Contenido inesperado") {
        "PAR0011"
    } else {
        "PAR0099"
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
    Note,
    Help,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Note => "note",
            Self::Help => "help",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    pub span: Span,
    pub message: String,
    pub primary: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    pub span: Span,
    pub replacement: String,
    pub message: String,
    /// True only when the edit is safe to apply without user interpretation.
    pub machine_applicable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructuredDiagnostic {
    pub code: String,
    pub severity: Severity,
    pub message: String,
    pub labels: Vec<Label>,
    pub notes: Vec<String>,
    pub helps: Vec<String>,
    pub suggestions: Vec<Suggestion>,
}

impl StructuredDiagnostic {
    pub fn new(
        code: impl Into<String>,
        severity: Severity,
        message: impl Into<String>,
        primary_span: Span,
    ) -> Self {
        Self {
            code: code.into(),
            severity,
            message: message.into(),
            labels: vec![Label {
                span: primary_span,
                message: String::new(),
                primary: true,
            }],
            notes: Vec::new(),
            helps: Vec::new(),
            suggestions: Vec::new(),
        }
    }

    pub fn label(mut self, span: Span, message: impl Into<String>) -> Self {
        self.labels.push(Label {
            span,
            message: message.into(),
            primary: false,
        });
        self
    }

    pub fn note(mut self, message: impl Into<String>) -> Self {
        self.notes.push(message.into());
        self
    }

    pub fn help(mut self, message: impl Into<String>) -> Self {
        self.helps.push(message.into());
        self
    }

    pub fn suggestion(
        mut self,
        span: Span,
        replacement: impl Into<String>,
        message: impl Into<String>,
        machine_applicable: bool,
    ) -> Self {
        self.suggestions.push(Suggestion {
            span,
            replacement: replacement.into(),
            message: message.into(),
            machine_applicable,
        });
        self
    }

    pub fn primary_span(&self) -> Span {
        self.labels
            .iter()
            .find(|label| label.primary)
            .map_or(Span::new(0, 0), |label| label.span)
    }

    pub fn to_legacy(&self) -> LegacyDiagnostic {
        LegacyDiagnostic {
            code: Some(self.code.clone()),
            message: format!(
                "{}: {}",
                self.severity.as_str(),
                self.message
            ),
            span: self.primary_span(),
        }
    }

    /// Render a stable, plain-text diagnostic. Coordinates are computed from
    /// the canonical source map; malformed spans are clamped at UTF-8 boundaries.
    pub fn render(&self, source: &SourceFile) -> String {
        self.render_with_tab_width(source, 4)
    }

    /// Render using the same configurable tab-stop policy as SourceFile.
    pub fn render_with_tab_width(&self, source: &SourceFile, tab_width: usize) -> String {
        use std::fmt::Write as _;

        let mut output = String::new();
        let _ = writeln!(
            output,
            "{}[{}]: {}",
            self.severity.as_str(),
            self.code,
            self.message
        );
        let mut labels = self.labels.clone();
        labels.sort_by_key(|label| (!label.primary, label.span.start, label.span.end));
        for label in labels {
            let span = source.clamp_span(label.span);
            let Some(location) = source.location_with_tab_width(span.start, tab_width) else {
                continue;
            };
            let line_text = source.line_text(location.line).unwrap_or("");
            let _ = writeln!(
                output,
                "  --> {}:{}:{}",
                source.name(),
                location.line,
                location.display_column
            );
            let _ = writeln!(output, "   |");
            let rendered_line = SourceFile::expand_tabs(line_text, tab_width);
            let _ = writeln!(output, "{:>3} | {}", location.line, rendered_line);
            let marked = source
                .slice(span)
                .unwrap_or("")
                .split(['\n', '\r'])
                .next()
                .unwrap_or("");
            let width = SourceFile::display_width(
                marked,
                location.display_column.saturating_sub(1),
                tab_width,
            )
            .max(1);
            let _ = write!(
                output,
                "   | {}^{}",
                " ".repeat(location.display_column.saturating_sub(1)),
                "~".repeat(width.saturating_sub(1))
            );
            if !label.message.is_empty() {
                let _ = write!(output, " {}", label.message);
            }
            output.push('\n');
        }
        for note in &self.notes {
            let _ = writeln!(output, "  = note: {note}");
        }
        for help in &self.helps {
            let _ = writeln!(output, "  = help: {help}");
        }
        for suggestion in &self.suggestions {
            let applicability = if suggestion.machine_applicable {
                "machine-applicable"
            } else {
                "needs-review"
            };
            let span = source.clamp_span(suggestion.span);
            if let Some(location) = source.location(span.start) {
                let _ = writeln!(
                    output,
                    "  = suggestion ({applicability}) at {}:{}:{}: {} -> {:?}",
                    source.name(),
                    location.line,
                    location.display_column,
                    suggestion.message,
                    suggestion.replacement
                );
            }
        }
        output
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceDiagnostic {
    pub file: FileId,
    pub diagnostic: StructuredDiagnostic,
}

impl SourceDiagnostic {
    pub fn new(file: FileId, diagnostic: StructuredDiagnostic) -> Self {
        Self { file, diagnostic }
    }

    pub fn primary_file_span(&self) -> FileSpan {
        FileSpan::new(self.file, self.diagnostic.primary_span())
    }

    /// Render using the canonical source registered for this diagnostic's FileId.
    pub fn render(&self, sources: &SourceMap) -> Option<String> {
        self.render_with_tab_width(sources, sources.config().tab_width)
    }

    pub fn render_with_tab_width(
        &self,
        sources: &SourceMap,
        tab_width: usize,
    ) -> Option<String> {
        Some(
            self.diagnostic
                .render_with_tab_width(sources.file(self.file)?, tab_width),
        )
    }
}

#[derive(Debug, Clone, Default)]
pub struct SourceDiagnosticBag {
    diagnostics: Vec<SourceDiagnostic>,
}

impl SourceDiagnosticBag {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, diagnostic: SourceDiagnostic) {
        if !self.diagnostics.contains(&diagnostic) {
            self.diagnostics.push(diagnostic);
        }
    }

    pub fn into_sorted(self) -> Vec<SourceDiagnostic> {
        let mut diagnostics = self.diagnostics;
        diagnostics.sort_by(|left, right| {
            let left_span = left.diagnostic.primary_span();
            let right_span = right.diagnostic.primary_span();
            left.file
                .cmp(&right.file)
                .then(left_span.start.cmp(&right_span.start))
                .then(left_span.end.cmp(&right_span.end))
                .then(left.diagnostic.severity.cmp(&right.diagnostic.severity))
                .then(left.diagnostic.code.cmp(&right.diagnostic.code))
                .then(left.diagnostic.message.cmp(&right.diagnostic.message))
        });
        diagnostics
    }

    pub fn len(&self) -> usize {
        self.diagnostics.len()
    }

    pub fn is_empty(&self) -> bool {
        self.diagnostics.is_empty()
    }
}

#[derive(Debug, Clone, Default)]
pub struct DiagnosticBag {
    diagnostics: Vec<StructuredDiagnostic>,
}

impl DiagnosticBag {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, diagnostic: StructuredDiagnostic) {
        if !self.diagnostics.contains(&diagnostic) {
            self.diagnostics.push(diagnostic);
        }
    }

    pub fn extend(&mut self, diagnostics: impl IntoIterator<Item = StructuredDiagnostic>) {
        for diagnostic in diagnostics {
            self.push(diagnostic);
        }
    }

    pub fn as_slice(&self) -> &[StructuredDiagnostic] {
        &self.diagnostics
    }

    pub fn into_sorted(self) -> Vec<StructuredDiagnostic> {
        let mut diagnostics = self.diagnostics;
        diagnostics.sort_by(|left, right| {
            let left_span = left.primary_span();
            let right_span = right.primary_span();
            left_span
                .start
                .cmp(&right_span.start)
                .then(left_span.end.cmp(&right_span.end))
                .then(left.severity.cmp(&right.severity))
                .then(left.code.cmp(&right.code))
                .then(left.message.cmp(&right.message))
        });
        diagnostics
    }

    pub fn into_legacy(self) -> Vec<LegacyDiagnostic> {
        self.into_sorted()
            .iter()
            .map(StructuredDiagnostic::to_legacy)
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.diagnostics.is_empty()
    }

    pub fn len(&self) -> usize {
        self.diagnostics.len()
    }
}

#[cfg(test)]
mod tests {
    use super::{DiagnosticBag, Severity, StructuredDiagnostic};
    use crate::{Span, source::SourceFile};

    #[test]
    fn diagnostic_keeps_stable_code_severity_labels_and_fixits() {
        let diagnostic = StructuredDiagnostic::new(
            "E1001",
            Severity::Error,
            "tipo incompatible",
            Span::new(0, 2),
        )
        .label(Span::new(3, 5), "tipo esperado")
        .note("la conversión no es implícita")
        .help("convierte el valor explícitamente")
        .suggestion(Span::new(0, 2), "42", "reemplazar literal", true);
        let source = SourceFile::new("types.aflyx", "ab cd");
        let rendered = diagnostic.render(&source);
        assert!(rendered.contains("error[E1001]"));
        assert!(rendered.contains("tipo esperado"));
        assert!(rendered.contains("machine-applicable"));
        assert_eq!(diagnostic.to_legacy().span, Span::new(0, 2));
    }

    #[test]
    fn source_diagnostics_keep_file_identity_and_sort_by_file_then_span() {
        use super::{SourceDiagnostic, SourceDiagnosticBag};

        let mut sources = crate::source::SourceMap::new();
        let first = sources
            .add_source("first.aflyx", "uno")
            .expect("first source");
        let second = sources
            .add_source("second.aflyx", "dos")
            .expect("second source");
        let first_diagnostic = StructuredDiagnostic::new(
            "E2001",
            Severity::Error,
            "primero",
            Span::new(0, 1),
        );
        let second_diagnostic = StructuredDiagnostic::new(
            "E2002",
            Severity::Warning,
            "segundo",
            Span::new(0, 1),
        );

        let source_diagnostic = SourceDiagnostic::new(second, second_diagnostic.clone());
        assert_eq!(
            source_diagnostic.primary_file_span(),
            crate::source::FileSpan::new(second, Span::new(0, 1))
        );
        let rendered = source_diagnostic.render(&sources).expect("known file");
        assert!(rendered.contains("second.aflyx:1:1"));

        let mut bag = SourceDiagnosticBag::new();
        bag.push(SourceDiagnostic::new(second, second_diagnostic.clone()));
        bag.push(SourceDiagnostic::new(first, first_diagnostic));
        bag.push(SourceDiagnostic::new(second, second_diagnostic));
        assert_eq!(bag.len(), 2);
        let sorted = bag.into_sorted();
        assert_eq!(sorted[0].file, first);
        assert_eq!(sorted[1].file, second);
    }

    #[test]
    fn diagnostic_bag_deduplicates_and_sorts_deterministically() {
        let first = StructuredDiagnostic::new("E0002", Severity::Error, "segundo", Span::new(8, 9));
        let second =
            StructuredDiagnostic::new("E0001", Severity::Error, "primero", Span::new(1, 2));
        let mut bag = DiagnosticBag::new();
        bag.push(first.clone());
        bag.push(second.clone());
        bag.push(first);
        assert_eq!(bag.len(), 2);
        let sorted = bag.into_sorted();
        assert_eq!(sorted[0].code, "E0001");
        assert_eq!(sorted[1].code, "E0002");
    }

    #[test]
    fn diagnostic_caret_uses_terminal_columns_for_tabs_and_wide_graphemes() {
        let source = SourceFile::new("visual.aflyx", "a\t界x");
        let diagnostic = StructuredDiagnostic::new(
            "E0099",
            Severity::Error,
            "carácter inválido",
            Span::new(5, 6),
        );
        let rendered = diagnostic.render(&source);
        assert!(rendered.contains("a   界x"));
        assert!(rendered.contains("   |       ^"));
        assert!(rendered.contains("visual.aflyx:1:7"));
    }

    #[test]
    fn diagnostic_renderer_uses_requested_tab_stop() {
        let mut sources = SourceMap::new();
        let file = sources.add_source("tabs.aflyx", "a\tb").expect("source");
        let diagnostic = SourceDiagnostic::new(
            file,
            StructuredDiagnostic::new(
                "T0001",
                Severity::Error,
                "tab position",
                Span::new(2, 3),
            ),
        );
        let narrow = diagnostic.render_with_tab_width(&sources, 4).unwrap();
        let wide = diagnostic.render_with_tab_width(&sources, 8).unwrap();
        assert_ne!(narrow, wide);
        assert!(narrow.contains("    ^"));
        assert!(wide.contains("        ^"));
    }

    #[test]
    fn semantic_diagnostic_catalog_is_stable_for_common_frontend_failures() {
        assert_eq!(
            super::semantic_diagnostic_code("Nombre no definido 'x'"),
            "SEM0001"
        );
        assert_eq!(
            super::semantic_diagnostic_code("La variable se utiliza antes de estar inicializada"),
            "FLOW0001"
        );
        assert_eq!(
            super::semantic_diagnostic_code("falta la capacidad 'Fs'"),
            "EFF0001"
        );
        assert_eq!(
            super::semantic_diagnostic_code("No se pudo inferir el tipo de retorno"),
            "TYP0002"
        );
        assert_eq!(
            super::semantic_diagnostic_code("tipo incompatible"),
            "TYP0001"
        );
    }

    #[test]
    fn structured_to_legacy_conversion_preserves_stable_code() {
        let diagnostic = super::StructuredDiagnostic::new(
            "LEX0030",
            super::Severity::Error,
            "Cadena sin cerrar",
            crate::Span::new(4, 9),
        );
        let legacy = diagnostic.to_legacy();
        assert_eq!(legacy.code.as_deref(), Some("LEX0030"));
        assert_eq!(legacy.message, "error: Cadena sin cerrar");
        assert_eq!(legacy.span, crate::Span::new(4, 9));
    }

    #[test]
    fn diagnostic_clamps_invalid_utf8_spans_before_rendering() {
        let source = SourceFile::new("unicode.aflyx", "áx");
        let diagnostic =
            StructuredDiagnostic::new("E0003", Severity::Error, "span corrupto", Span::new(1, 2));
        let rendered = diagnostic.render(&source);
        assert!(rendered.contains("unicode.aflyx:1:1"));
    }
}
