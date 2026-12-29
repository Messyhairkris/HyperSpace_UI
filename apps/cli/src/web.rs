//! `stack-cli build --target web`: the web player (WebAssembly and its JavaScript, from
//! `cargo xtask web`) and a stack in one HTML file, which runs from a disk or any web server with
//! nothing installed. Everything is inside the file: the stack and the player as base64.

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The page: markup, styles and the part that keeps people's changes in their browser. A word
/// between `%%` marks is filled in by [`page`].
const PAGE: &str = include_str!("page.html");

/// The HTML page: `js` is wasm-bindgen's `--target web` module, `wasm` its WebAssembly, `stack`
/// a .stack file's bytes.
pub fn page(title: &str, js: &str, wasm: &[u8], stack: &[u8]) -> String {
    let mut html = String::with_capacity(PAGE.len() + js.len() + (wasm.len() + stack.len()) / 3 * 4 + 1024);
    // One pass over the page's own text, so nothing in a stack or the player is taken for a mark.
    for (i, part) in PAGE.split("%%").enumerate() {
        if i % 2 == 0 {
            html.push_str(part);
            continue;
        }
        match part {
            "TITLE" => html.push_str(&escape_html(title)),
            // The module runs inline: nothing in it may close the script element early.
            "JS" => html.push_str(&js.replace("</script", "<\\/script")),
            "NAME" => html.push_str(&serde_json::Value::from(title).to_string().replace('<', "\\u003c")),
            "BUILD" => html.push_str(&hs_format::bundle::build_id(stack)),
            "WASM" => html.push_str(&hs_format::base64(wasm)),
            "STACK" => html.push_str(&hs_format::base64(stack)),
            _ => {}
        }
    }
    html
}
#[cfg(test)]
mod tests {
    use super::page;

    #[test]
    fn the_page_holds_player_and_stack() {
        let html = page("A <b> stack", "export function start() {} // </script>", &[0, 97, 115, 109], b"stack");
        assert!(html.contains("<title>A &lt;b&gt; stack</title>"));
        assert!(html.contains("AGFzbQ=="), "the wasm");
        assert!(html.contains("c3RhY2s="), "the stack");
        assert!(!html.contains("// </script>"), "the module cannot close its own script element");
        assert_eq!(html.matches("</script>").count(), 1);
        assert!(html.contains(&hs_format::bundle::build_id(b"stack")), "the build the browser's copy is compared with");
        assert!(!html.contains("%%"), "every mark is filled in");
    }

    #[test]
    fn a_stacks_name_cannot_break_out_of_the_page() {
        let html = page("</script><b>\"%%WASM%%", "", b"wasm", b"");
        assert_eq!(html.matches("</script>").count(), 1);
        assert_eq!(html.matches("d2FzbQ==").count(), 1, "a mark in a name is only words");
    }
}
