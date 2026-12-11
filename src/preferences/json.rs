//! Documento JSON mínimo y propio: parser y renderizador sin dependencias.
//!
//! Conserva el orden de claves y los valores desconocidos (el motor los
//! reemite), acepta un BOM UTF-8 inicial y limita la profundidad de anidamiento.
//! Es la capa interna que usan el esquema y la persistencia.

pub(super) type JsonObject = Vec<(String, Json)>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Json {
    Null,
    Bool(bool),
    /// Número JSON original validado; no se convierte por float y se reemite.
    Number(String),
    String(String),
    Array(Vec<Json>),
    Object(JsonObject),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Problem {
    Corrupt(String),
    UnsupportedVersion { found: String, supported: u32 },
}
pub(super) fn obj_get<'a>(object: &'a JsonObject, key: &str) -> Option<&'a Json> {
    object
        .iter()
        .find(|(candidate, _)| candidate == key)
        .map(|(_, value)| value)
}

pub(super) fn obj_set(object: &mut JsonObject, key: &str, value: Json) {
    if let Some((_, existing)) = object.iter_mut().find(|(candidate, _)| candidate == key) {
        *existing = value;
    } else {
        object.push((key.to_owned(), value));
    }
}
const MAX_JSON_DEPTH: usize = 128;
struct Parser<'a> {
    text: &'a str,
    pos: usize,
}

impl<'a> Parser<'a> {
    fn err<T>(&self, message: &str) -> Result<T, String> {
        Err(format!("{message} (byte {})", self.pos))
    }

    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.pos += 1;
        }
    }

    fn expect_literal(&mut self, literal: &str, value: Json) -> Result<Json, String> {
        if self
            .text
            .get(self.pos..)
            .is_some_and(|rest| rest.starts_with(literal))
        {
            self.pos += literal.len();
            Ok(value)
        } else {
            self.err("valor JSON literal no válido")
        }
    }

    fn parse_value(&mut self, depth: usize) -> Result<Json, String> {
        if depth > MAX_JSON_DEPTH {
            return self.err("anidamiento JSON demasiado profundo");
        }
        self.skip_ws();
        match self.peek() {
            None => self.err("se esperaba un valor JSON"),
            Some(b'n') => self.expect_literal("null", Json::Null),
            Some(b't') => self.expect_literal("true", Json::Bool(true)),
            Some(b'f') => self.expect_literal("false", Json::Bool(false)),
            Some(b'"') => Ok(Json::String(self.parse_string()?)),
            Some(b'[') => self.parse_array(depth + 1),
            Some(b'{') => self.parse_object(depth + 1),
            Some(b'-' | b'0'..=b'9') => self.parse_number(),
            Some(_) => self.err("valor JSON inesperado"),
        }
    }

    fn parse_array(&mut self, depth: usize) -> Result<Json, String> {
        self.pos += 1; // [
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Json::Array(items));
        }
        loop {
            items.push(self.parse_value(depth)?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Json::Array(items));
                }
                _ => return self.err("se esperaba `,` o `]` en el array"),
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<Json, String> {
        self.pos += 1; // {
        let mut object = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Json::Object(object));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return self.err("se esperaba una clave string en el objeto");
            }
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return self.err("se esperaba `:` en el objeto");
            }
            self.pos += 1;
            let value = self.parse_value(depth)?;
            obj_set(&mut object, &key, value);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Json::Object(object));
                }
                _ => return self.err("se esperaba `,` o `}` en el objeto"),
            }
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        debug_assert_eq!(self.peek(), Some(b'"'));
        self.pos += 1;
        let mut output = String::new();
        let mut chunk_start = self.pos;
        loop {
            let Some(byte) = self.peek() else {
                return self.err("cadena sin cerrar");
            };
            match byte {
                b'"' => {
                    output.push_str(&self.text[chunk_start..self.pos]);
                    self.pos += 1;
                    return Ok(output);
                }
                b'\\' => {
                    output.push_str(&self.text[chunk_start..self.pos]);
                    self.pos += 1;
                    let Some(escape) = self.peek() else {
                        return self.err("escape incompleto");
                    };
                    self.pos += 1;
                    match escape {
                        b'"' => output.push('"'),
                        b'\\' => output.push('\\'),
                        b'/' => output.push('/'),
                        b'b' => output.push('\u{0008}'),
                        b'f' => output.push('\u{000C}'),
                        b'n' => output.push('\n'),
                        b'r' => output.push('\r'),
                        b't' => output.push('\t'),
                        b'u' => {
                            let first = self.read_hex4()?;
                            let scalar = if (0xD800..=0xDBFF).contains(&first) {
                                if self.peek() == Some(b'\\')
                                    && self.text.as_bytes().get(self.pos + 1) == Some(&b'u')
                                {
                                    self.pos += 2;
                                    let second = self.read_hex4()?;
                                    if !(0xDC00..=0xDFFF).contains(&second) {
                                        return self.err("surrogate bajo no válido");
                                    }
                                    0x1_0000
                                        + ((u32::from(first) - 0xD800) << 10)
                                        + (u32::from(second) - 0xDC00)
                                } else {
                                    return self.err("surrogate alto sin par");
                                }
                            } else if (0xDC00..=0xDFFF).contains(&first) {
                                return self.err("surrogate bajo sin par");
                            } else {
                                u32::from(first)
                            };
                            let Some(character) = char::from_u32(scalar) else {
                                return self.err("escape Unicode no válido");
                            };
                            output.push(character);
                        }
                        _ => return self.err("escape no válido"),
                    }
                    chunk_start = self.pos;
                }
                0x00..=0x1F => return self.err("control sin escapar en cadena"),
                _ => self.pos += 1,
            }
        }
    }

    fn read_hex4(&mut self) -> Result<u16, String> {
        let Some(hex) = self.text.get(self.pos..self.pos + 4) else {
            return self.err("escape Unicode incompleto");
        };
        if hex.len() != 4 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return self.err("escape Unicode no válido");
        }
        let value =
            u16::from_str_radix(hex, 16).map_err(|_| "escape Unicode no válido".to_owned())?;
        self.pos += 4;
        Ok(value)
    }

    fn parse_number(&mut self) -> Result<Json, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => {
                self.pos += 1;
                if matches!(self.peek(), Some(b'0'..=b'9')) {
                    return self.err("cero inicial no válido en número");
                }
            }
            Some(b'1'..=b'9') => {
                self.pos += 1;
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return self.err("número no válido"),
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return self.err("fracción no válida en número");
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return self.err("exponente no válido en número");
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        Ok(Json::Number(self.text[start..self.pos].to_owned()))
    }
}

impl Json {
    pub(super) fn parse(text: &str) -> Result<Self, String> {
        // Un BOM UTF-8 inicial no forma parte del JSON; se consume una sola vez
        // para que un archivo guardado por Notepad cargue como válido. El BOM
        // nunca se reemite: la siguiente escritura sale sin él.
        let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
        let mut parser = Parser { text, pos: 0 };
        let value = parser.parse_value(0)?;
        parser.skip_ws();
        if parser.pos != text.len() {
            return parser.err("contenido extra después del JSON");
        }
        Ok(value)
    }
}
pub(super) fn render_json(value: &Json, out: &mut String, level: usize) {
    match value {
        Json::Null => out.push_str("null"),
        Json::Bool(true) => out.push_str("true"),
        Json::Bool(false) => out.push_str("false"),
        Json::Number(raw) => out.push_str(raw),
        Json::String(value) => render_string(value, out),
        Json::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                out.push('\n');
                pad(out, (level + 1) * 2);
                render_json(item, out, level + 1);
            }
            out.push('\n');
            pad(out, level * 2);
            out.push(']');
        }
        Json::Object(object) => {
            if object.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            for (index, (key, item)) in object.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                out.push('\n');
                pad(out, (level + 1) * 2);
                render_string(key, out);
                out.push_str(": ");
                render_json(item, out, level + 1);
            }
            out.push('\n');
            pad(out, level * 2);
            out.push('}');
        }
    }
}

fn pad(out: &mut String, spaces: usize) {
    for _ in 0..spaces {
        out.push(' ');
    }
}

fn render_string(value: &str, out: &mut String) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    out.push('"');
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let code = c as u32 as usize;
                out.push_str("\\u00");
                out.push(HEX[code >> 4] as char);
                out.push(HEX[code & 0x0F] as char);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use crate::preferences::model::*;
    use crate::preferences::store::*;

    #[test]
    fn json_escape_roundtrip_unicode_controls_quotes_and_backslashes() {
        let mut preferences = Preferences::default();
        preferences.hotkeys.capture =
            "Ctrl+\"Impr Pant\"\\\n\r\t\u{0008}\u{000C}\u{0001} ñ é 😀 Mayús".into();
        let text = serialize(&preferences);
        let decoded = deserialize(&text).unwrap();
        assert_eq!(decoded, preferences);
    }

    #[test]
    fn string_escape_parser_accepts_unicode_surrogate_pairs_and_escaped_slash() {
        let text =
            r#"{"version":1,"language":"es","hotkeys":{"capture":"\u0043trl+\/\ud83d\ude00"}}"#;
        let preferences = deserialize(text).unwrap();
        assert_eq!(preferences.hotkeys.capture, "Ctrl+/😀");
    }
}
