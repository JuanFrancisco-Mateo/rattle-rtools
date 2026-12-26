#![targets("x86_64-linux")]

// rtools — servidor MCP por stdio con dos herramientas: stats y grep.
// Dialecto Rust: es azúcar de Rattle; se verifica que es seguro (sin UB) y las
// operaciones comprobadas (overflow, índices) panican en vez de corromper memoria.

use std::io::{self, Read, Write};

mod stats;
mod grep;

// ---------- JSON mínimo ----------

// Los números guardan su texto original para devolver el `id` tal cual llegó.
enum J {
    S(String),
    N(String),
    B(bool),
    Nul,
    A(Vec<J>),
    O(Vec<(String, J)>),
}

fn bytes_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

fn str_eq(a: &str, b: &str) -> bool {
    bytes_eq(a.as_bytes(), b.as_bytes())
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Parser<'a> {
    fn ws(&mut self) {
        while self.i < self.b.len() {
            let c = self.b[self.i];
            if c == 32 || c == 9 || c == 10 || c == 13 {
                self.i += 1;
            } else {
                break;
            }
        }
    }

    fn value(&mut self) -> Option<J> {
        self.ws();
        if self.i >= self.b.len() {
            return None;
        }
        let c = self.b[self.i];
        if c == 34 {
            let s = self.string()?;
            Some(J::S(s))
        } else if c == 123 {
            self.object()
        } else if c == 91 {
            self.array()
        } else if c == 116 {
            self.word(b"true")?;
            Some(J::B(true))
        } else if c == 102 {
            self.word(b"false")?;
            Some(J::B(false))
        } else if c == 110 {
            self.word(b"null")?;
            Some(J::Nul)
        } else if c == 45 || (c >= 48 && c <= 57) {
            self.number()
        } else {
            None
        }
    }

    fn word(&mut self, w: &[u8]) -> Option<()> {
        if self.i + w.len() > self.b.len() {
            return None;
        }
        let mut k = 0;
        while k < w.len() {
            if self.b[self.i + k] != w[k] {
                return None;
            }
            k += 1;
        }
        self.i += w.len();
        Some(())
    }

    fn number(&mut self) -> Option<J> {
        let start = self.i;
        while self.i < self.b.len() {
            let c = self.b[self.i];
            let digit = c >= 48 && c <= 57;
            let other = c == 45 || c == 43 || c == 46 || c == 101 || c == 69;
            if digit || other {
                self.i += 1;
            } else {
                break;
            }
        }
        if self.i == start {
            return None;
        }
        // Se devuelve el texto crudo: no hace falta interpretar el número.
        match String::from_utf8(self.b[start..self.i].to_vec()) {
            Ok(raw) => Some(J::N(raw)),
            Err(_) => None,
        }
    }

    fn string(&mut self) -> Option<String> {
        if self.i >= self.b.len() || self.b[self.i] != 34 {
            return None;
        }
        self.i += 1;
        let mut out: Vec<u8> = Vec::new();
        while self.i < self.b.len() {
            let c = self.b[self.i];
            self.i += 1;
            if c == 34 {
                return match String::from_utf8(out) {
                    Ok(s) => Some(s),
                    Err(_) => None,
                };
            }
            if c == 92 {
                if self.i >= self.b.len() {
                    return None;
                }
                let e = self.b[self.i];
                self.i += 1;
                if e == 110 {
                    out.push(10);
                } else if e == 116 {
                    out.push(9);
                } else if e == 114 {
                    out.push(13);
                } else if e == 98 {
                    out.push(8);
                } else if e == 102 {
                    out.push(12);
                } else if e == 117 {
                    // \uXXXX: shortcut: solo se decodifica ASCII; el resto pasa a '?'.
                    if self.i + 4 > self.b.len() {
                        return None;
                    }
                    let mut v: u32 = 0;
                    let mut k = 0;
                    while k < 4 {
                        let h = self.b[self.i + k];
                        let d = if h >= 48 && h <= 57 {
                            h - 48
                        } else if h >= 97 && h <= 102 {
                            h - 87
                        } else if h >= 65 && h <= 70 {
                            h - 55
                        } else {
                            return None;
                        };
                        v = v * 16 + (d as u32);
                        k += 1;
                    }
                    self.i += 4;
                    if v < 128 {
                        out.push(v as u8);
                    } else {
                        out.push(63);
                    }
                } else {
                    out.push(e);
                }
            } else {
                out.push(c);
            }
        }
        None
    }

    fn object(&mut self) -> Option<J> {
        self.i += 1;
        let mut pairs: Vec<(String, J)> = Vec::new();
        self.ws();
        if self.i < self.b.len() && self.b[self.i] == 125 {
            self.i += 1;
            return Some(J::O(pairs));
        }
        loop {
            self.ws();
            let key = self.string()?;
            self.ws();
            if self.i >= self.b.len() || self.b[self.i] != 58 {
                return None;
            }
            self.i += 1;
            let val = self.value()?;
            pairs.push((key, val));
            self.ws();
            if self.i >= self.b.len() {
                return None;
            }
            let c = self.b[self.i];
            self.i += 1;
            if c == 44 {
                continue;
            }
            if c == 125 {
                return Some(J::O(pairs));
            }
            return None;
        }
    }

    fn array(&mut self) -> Option<J> {
        self.i += 1;
        let mut items: Vec<J> = Vec::new();
        self.ws();
        if self.i < self.b.len() && self.b[self.i] == 93 {
            self.i += 1;
            return Some(J::A(items));
        }
        loop {
            let v = self.value()?;
            items.push(v);
            self.ws();
            if self.i >= self.b.len() {
                return None;
            }
            let c = self.b[self.i];
            self.i += 1;
            if c == 44 {
                continue;
            }
            if c == 93 {
                return Some(J::A(items));
            }
            return None;
        }
    }
}

fn parse(text: &str) -> Option<J> {
    let mut p = Parser {
        b: text.as_bytes(),
        i: 0,
    };
    p.value()
}

fn field<'a>(j: &'a J, name: &str) -> Option<&'a J> {
    match j {
        J::O(pairs) => {
            let mut i = 0;
            while i < pairs.len() {
                if str_eq(pairs[i].0.as_str(), name) {
                    return Some(&pairs[i].1);
                }
                i += 1;
            }
            None
        }
        _ => None,
    }
}

fn as_text<'a>(j: &'a J) -> Option<&'a str> {
    match j {
        J::S(s) => Some(s.as_str()),
        _ => None,
    }
}

fn esc(s: &str) -> String {
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == 34 {
            out.push(92);
            out.push(34);
        } else if c == 92 {
            out.push(92);
            out.push(92);
        } else if c == 10 {
            out.push(92);
            out.push(110);
        } else if c == 13 {
            out.push(92);
            out.push(114);
        } else if c == 9 {
            out.push(92);
            out.push(116);
        } else if c < 32 {
            out.push(32);
        } else {
            out.push(c);
        }
        i += 1;
    }
    match String::from_utf8(out) {
        Ok(t) => t,
        Err(_) => String::new(),
    }
}

fn raw_id(j: &J) -> String {
    match j {
        J::N(raw) => raw.as_str().to_string(),
        J::S(s) => {
            let mut t = String::new();
            t.push_str("\"");
            t.push_str(&esc(s.as_str()));
            t.push_str("\"");
            t
        }
        _ => "null".to_string(),
    }
}

// ---------- herramientas ----------

fn is_space(c: u8) -> bool {
    c == 32 || c == 9 || c == 10 || c == 13
}

fn is_sep(c: u8) -> bool {
    is_space(c) || c == 44 || c == 91 || c == 93
}

fn parse_nat(token: &str) -> Result<u64, String> {
    match token.parse::<u64>() {
        Ok(v) => Ok(v),
        Err(_) => Err(token.to_string()),
    }
}

fn tool_stats(text: &str) -> Result<String, String> {
    let b = text.as_bytes();
    let mut nums: Vec<u64> = Vec::new();
    let mut min: u64 = u64::MAX;
    let mut max: u64 = u64::MIN;
    let mut start = 0;
    let mut i = 0;
    // Suma parcial para que la suma quepa en u64 antes de llamar al núcleo verificado.
    let mut checking: u64 = 0;
    while i <= b.len() {
        if i == b.len() || is_sep(b[i]) {
            if i > start {
                let piece = &text[start..i];
                match parse_nat(piece) {
                    Ok(v) => {
                        match checking.checked_add(v) {
                            Some(next) => checking = next,
                            None => return Err("suma demasiado grande para u64".to_string()),
                        }
                        nums.push(v);
                        if v < min {
                            min = v;
                        }
                        if v > max {
                            max = v;
                        }
                    }
                    Err(tok) => return Err(tok),
                }
            }
            start = i + 1;
        }
        i += 1;
    }
    let count = nums.len();
    if count == 0 {
        return Ok("count\t0".to_string());
    }
    let sum = stats::sum(nums.as_slice());
    let mean = (sum as f64) / (count as f64);
    let mut out = String::new();
    out.push_str(&format!("count\t{}\n", count));
    out.push_str(&format!("sum\t{}\n", sum));
    out.push_str(&format!("min\t{}\n", min));
    out.push_str(&format!("max\t{}\n", max));
    out.push_str(&format!("mean\t{:.4}", mean));
    Ok(out)
}

fn tool_grep(text: &str, pattern: &str) -> Result<String, String> {
    let pat = pattern.as_bytes();
    if pat.len() == 0 {
        return Err("pattern vacío".to_string());
    }
    let b = text.as_bytes();
    let limit: usize = 200;
    let mut out = String::new();
    let mut found: usize = 0;
    let mut line_no: usize = 1;
    let mut start = 0;
    let mut i = 0;
    loop {
        let done = i == b.len();
        if done || b[i] == 10 {
            let mut end = i;
            if end > start && b[end - 1] == 13 {
                end -= 1;
            }
            let line = &b[start..end];
            if grep::line_has(line, pat) {
                found += 1;
                if found <= limit {
                    match String::from_utf8(line.to_vec()) {
                        Ok(l) => {
                            out.push_str(&format!("{}: {}\n", line_no, l));
                        }
                        Err(_) => {
                            out.push_str(&format!("{}: (bytes no UTF-8)\n", line_no));
                        }
                    }
                }
            }
            line_no += 1;
            start = i + 1;
        }
        i += 1;
        if done {
            break;
        }
    }
    if found == 0 {
        return Ok("sin coincidencias".to_string());
    }
    if found > limit {
        out.push_str(&format!("... {} coincidencias más\n", found - limit));
    }
    Ok(out)
}

// ---------- MCP ----------

fn tools_json() -> String {
    let mut t = String::new();
    t.push_str("{\"tools\":[");
    t.push_str("{\"name\":\"stats\",\"description\":\"Estadísticas (count, sum, min, max, mean) de los enteros de un texto.\",");
    t.push_str("\"inputSchema\":{\"type\":\"object\",\"properties\":{\"text\":{\"type\":\"string\",\"description\":\"Enteros separados por espacios o comas\"}},\"required\":[\"text\"]}},");
    t.push_str("{\"name\":\"grep\",\"description\":\"Devuelve las líneas del texto que contienen un texto literal, numeradas desde 1.\",");
    t.push_str("\"inputSchema\":{\"type\":\"object\",\"properties\":{\"text\":{\"type\":\"string\"},\"pattern\":{\"type\":\"string\"}},\"required\":[\"text\",\"pattern\"]}}");
    t.push_str("]}");
    t
}

fn result_line(id: &str, result: &str) -> String {
    let mut t = String::new();
    t.push_str("{\"jsonrpc\":\"2.0\",\"id\":");
    t.push_str(id);
    t.push_str(",\"result\":");
    t.push_str(result);
    t.push_str("}");
    t
}

fn error_line(id: &str, code: i32, message: &str) -> String {
    let mut t = String::new();
    t.push_str("{\"jsonrpc\":\"2.0\",\"id\":");
    t.push_str(id);
    t.push_str(&format!(",\"error\":{{\"code\":{},\"message\":\"{}\"}}}}", code, esc(message)));
    t
}

fn tool_result(id: &str, text: &str, is_error: bool) -> String {
    let flag = if is_error { "true" } else { "false" };
    let mut res = String::new();
    res.push_str("{\"content\":[{\"type\":\"text\",\"text\":\"");
    res.push_str(&esc(text));
    res.push_str("\"}],\"isError\":");
    res.push_str(flag);
    res.push_str("}");
    result_line(id, &res)
}

fn handle(line: &str) -> Option<String> {
    let root = parse(line)?;
    let id = field(&root, "id")?;
    let id_text = raw_id(id);
    let method = match field(&root, "method") {
        Some(m) => match as_text(m) {
            Some(s) => s,
            None => return Some(error_line(&id_text, -32600, "method no es texto")),
        },
        None => return Some(error_line(&id_text, -32600, "falta method")),
    };
    if str_eq(method, "initialize") {
        let mut pv = String::from("2024-11-05");
        if let Some(params) = field(&root, "params") {
            if let Some(v) = field(params, "protocolVersion") {
                if let Some(s) = as_text(v) {
                    pv = s.to_string();
                }
            }
        }
        let mut res = String::new();
        res.push_str("{\"protocolVersion\":\"");
        res.push_str(&esc(&pv));
        res.push_str("\",\"capabilities\":{\"tools\":{}},\"serverInfo\":{\"name\":\"rtools\",\"version\":\"0.2.0\"}}");
        return Some(result_line(&id_text, &res));
    }
    if str_eq(method, "ping") {
        return Some(result_line(&id_text, "{}"));
    }
    if str_eq(method, "tools/list") {
        return Some(result_line(&id_text, &tools_json()));
    }
    if str_eq(method, "tools/call") {
        let params = match field(&root, "params") {
            Some(p) => p,
            None => return Some(error_line(&id_text, -32602, "faltan params")),
        };
        let name = match field(params, "name") {
            Some(n) => match as_text(n) {
                Some(s) => s,
                None => return Some(error_line(&id_text, -32602, "name no es texto")),
            },
            None => return Some(error_line(&id_text, -32602, "falta name")),
        };
        if !str_eq(name, "stats") && !str_eq(name, "grep") {
            return Some(error_line(&id_text, -32602, "herramienta desconocida"));
        }
        let args = match field(params, "arguments") {
            Some(a) => a,
            None => return Some(tool_result(&id_text, "faltan arguments", true)),
        };
        let text = match field(args, "text") {
            Some(v) => match as_text(v) {
                Some(s) => s,
                None => return Some(tool_result(&id_text, "text no es texto", true)),
            },
            None => return Some(tool_result(&id_text, "falta text", true)),
        };
        if str_eq(name, "stats") {
            return Some(match tool_stats(text) {
                Ok(t) => tool_result(&id_text, &t, false),
                Err(bad) => tool_result(&id_text, &format!("no es un entero: {}", bad), true),
            });
        }
        let pattern = match field(args, "pattern") {
            Some(v) => match as_text(v) {
                Some(s) => s,
                None => return Some(tool_result(&id_text, "pattern no es texto", true)),
            },
            None => return Some(tool_result(&id_text, "falta pattern", true)),
        };
        return Some(match tool_grep(text, pattern) {
            Ok(t) => tool_result(&id_text, &t, false),
            Err(msg) => tool_result(&id_text, &msg, true),
        });
    }
    if str_eq(method, "prompts/list") {
        return Some(result_line(&id_text, "{\"prompts\":[]}"));
    }
    if str_eq(method, "resources/list") {
        return Some(result_line(&id_text, "{\"resources\":[]}"));
    }
    if str_eq(method, "resources/templates/list") {
        return Some(result_line(&id_text, "{\"resourceTemplates\":[]}"));
    }
    Some(error_line(&id_text, -32601, "método desconocido"))
}

// Servidor MCP por stdio (modo por defecto y `rtools serve`).
fn serve() -> std::process::ExitCode {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    loop {
        let mut line = String::new();
        match stdin.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(_) => break,
        }
        let trimmed = line.trim();
        if trimmed.len() == 0 {
            continue;
        }
        let resp = match handle(trimmed) {
            Some(r) => r,
            None => {
                // Notificación (sin id) o línea que no es JSON: nada que responder.
                if parse(trimmed).is_none() {
                    let mut e = String::new();
                    e.push_str("{\"jsonrpc\":\"2.0\",\"id\":null,\"error\":{\"code\":-32700,\"message\":\"parse error\"}}\n");
                    e
                } else {
                    continue;
                }
            }
        };
        let mut payload = resp;
        payload.push('\n');
        match stdout.write_all(payload.as_bytes()) {
            Ok(_) => {}
            Err(_) => break,
        }
        match stdout.flush() {
            Ok(_) => {}
            Err(_) => break,
        }
    }
    std::process::ExitCode::SUCCESS
}


// ---------- CLI de demos y selftest ----------

fn has(hay: &str, needle: &str) -> bool {
    let h = hay.as_bytes();
    let n = needle.as_bytes();
    if n.len() == 0 {
        return true;
    }
    if n.len() > h.len() {
        return false;
    }
    let mut i = 0;
    while i + n.len() <= h.len() {
        if bytes_eq(&h[i..i + n.len()], n) {
            return true;
        }
        i += 1;
    }
    false
}

fn out_has(r: &Option<String>, needle: &str) -> bool {
    match r {
        Some(s) => has(s.as_str(), needle),
        None => false,
    }
}

fn read_stdin() -> String {
    // shortcut: si la entrada no es UTF-8 válido, read_to_string falla y se queda lo leído.
    let mut s = String::new();
    match io::stdin().read_to_string(&mut s) {
        Ok(_) => s,
        Err(_) => s,
    }
}

// Imprime la salida de la herramienta y añade salto de línea si no lo trae.
fn emit(t: &str) {
    print!("{}", t);
    let b = t.as_bytes();
    if b.len() == 0 || b[b.len() - 1] != 10 {
        println!();
    }
}

fn arg_or_stdin(next: Option<String>) -> String {
    match next {
        Some(a) => {
            if str_eq(a.as_str(), "-") {
                read_stdin()
            } else {
                a
            }
        }
        None => read_stdin(),
    }
}

fn cli(mut args: std::env::Args) -> std::process::ExitCode {
    let sub = match args.next() {
        Some(s) => s,
        None => {
            eprintln!("error: uso: rtools cli stats [texto|-] | rtools cli grep <pattern> [texto|-]");
            return std::process::ExitCode::from(1);
        }
    };
    if str_eq(sub.as_str(), "stats") {
        let text = arg_or_stdin(args.next());
        return match tool_stats(text.as_str()) {
            Ok(t) => {
                emit(t.as_str());
                std::process::ExitCode::SUCCESS
            }
            Err(bad) => {
                eprintln!("error: no es un entero: {}", bad);
                std::process::ExitCode::from(1)
            }
        };
    }
    if str_eq(sub.as_str(), "grep") {
        let pattern = match args.next() {
            Some(p) => p,
            None => {
                eprintln!("error: falta pattern");
                return std::process::ExitCode::from(1);
            }
        };
        let text = arg_or_stdin(args.next());
        return match tool_grep(text.as_str(), pattern.as_str()) {
            Ok(t) => {
                emit(t.as_str());
                std::process::ExitCode::SUCCESS
            }
            Err(msg) => {
                eprintln!("error: {}", msg);
                std::process::ExitCode::from(1)
            }
        };
    }
    eprintln!("error: subcomando desconocido: {}", sub);
    std::process::ExitCode::from(1)
}

fn selftest() -> std::process::ExitCode {
    let mut ok: usize = 0;
    let mut bad: usize = 0;

    // 1. initialize
    let r = handle("{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-06-18\"}}");
    if out_has(&r, "\"protocolVersion\":\"2025-06-18\"") {
        ok += 1;
    } else {
        bad += 1;
        println!("selftest fallo: initialize");
    }

    // 2. tools/list
    let r = handle("{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\"}");
    if out_has(&r, "\"name\":\"stats\"") && out_has(&r, "\"name\":\"grep\"") {
        ok += 1;
    } else {
        bad += 1;
        println!("selftest fallo: tools/list");
    }

    // 3. stats
    let r = handle("{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/call\",\"params\":{\"name\":\"stats\",\"arguments\":{\"text\":\"3 1 4 1 5\"}}}");
    if out_has(&r, "count\\t5")
        && out_has(&r, "sum\\t14")
        && out_has(&r, "min\\t1")
        && out_has(&r, "max\\t5")
        && out_has(&r, "mean\\t2.8000")
        && out_has(&r, "\"isError\":false")
    {
        ok += 1;
    } else {
        bad += 1;
        println!("selftest fallo: tools/call stats");
    }

    // 4. grep con coincidencias
    let r = handle("{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"tools/call\",\"params\":{\"name\":\"grep\",\"arguments\":{\"text\":\"uno\\ndos\\nuno dos\\n\",\"pattern\":\"uno\"}}}");
    if out_has(&r, "1: uno\\n3: uno dos") && out_has(&r, "\"isError\":false") {
        ok += 1;
    } else {
        bad += 1;
        println!("selftest fallo: tools/call grep con coincidencias");
    }

    // 5. grep sin coincidencias
    let r = handle("{\"jsonrpc\":\"2.0\",\"id\":5,\"method\":\"tools/call\",\"params\":{\"name\":\"grep\",\"arguments\":{\"text\":\"uno\\ndos\\n\",\"pattern\":\"zzz\"}}}");
    if out_has(&r, "sin coincidencias") && out_has(&r, "\"isError\":false") {
        ok += 1;
    } else {
        bad += 1;
        println!("selftest fallo: tools/call grep sin coincidencias");
    }

    // 6. grep con patrón vacío
    let r = handle("{\"jsonrpc\":\"2.0\",\"id\":6,\"method\":\"tools/call\",\"params\":{\"name\":\"grep\",\"arguments\":{\"text\":\"a\",\"pattern\":\"\"}}}");
    if out_has(&r, "\"isError\":true") && out_has(&r, "pattern vacío") {
        ok += 1;
    } else {
        bad += 1;
        println!("selftest fallo: tools/call grep patrón vacío");
    }

    // 7. ping
    let r = handle("{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"ping\"}");
    if out_has(&r, "\"result\":{}") {
        ok += 1;
    } else {
        bad += 1;
        println!("selftest fallo: ping");
    }

    // 8. método desconocido
    let r = handle("{\"jsonrpc\":\"2.0\",\"id\":8,\"method\":\"no/existe\"}");
    if out_has(&r, "\"code\":-32601") {
        ok += 1;
    } else {
        bad += 1;
        println!("selftest fallo: método desconocido");
    }

    // 9. notificación sin id: no responde
    let r = handle("{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}");
    match r {
        None => {
            ok += 1;
        }
        Some(_) => {
            bad += 1;
            println!("selftest fallo: notificación sin id devolvió respuesta");
        }
    }

    if bad == 0 {
        println!("selftest {}/{} ok", ok, ok);
        std::process::ExitCode::SUCCESS
    } else {
        println!("selftest {} ok, {} fallos", ok, bad);
        std::process::ExitCode::from(1)
    }
}

fn main() -> std::process::ExitCode {
    let mut args = std::env::args();
    args.next();
    let mode = match args.next() {
        Some(m) => m,
        None => return serve(),
    };
    let m = mode.as_str();
    if str_eq(m, "serve") {
        return serve();
    }
    if str_eq(m, "--version") || str_eq(m, "-V") {
        println!("rtools 0.2.0");
        return std::process::ExitCode::SUCCESS;
    }
    if str_eq(m, "--help") || str_eq(m, "-h") {
        println!("rtools 0.2.0 — servidor MCP por stdio (stats y grep) y CLI de demos");
        println!();
        println!("uso:");
        println!("  rtools                                  servidor MCP por stdio (igual que `rtools serve`)");
        println!("  rtools cli stats [texto|-]              count/sum/min/max/mean de enteros (sin texto o '-' lee stdin)");
        println!("  rtools cli grep <pattern> [texto|-]     líneas que contienen el literal");
        println!("  rtools --selftest                       batería interna de pruebas");
        println!("  rtools --version                        versión");
        println!("  rtools --help                           esta ayuda");
        return std::process::ExitCode::SUCCESS;
    }
    if str_eq(m, "--selftest") {
        return selftest();
    }
    if str_eq(m, "cli") {
        return cli(args);
    }
    eprintln!("error: modo desconocido: {}", m);
    eprintln!("prueba: rtools --help");
    std::process::ExitCode::from(2)
}
