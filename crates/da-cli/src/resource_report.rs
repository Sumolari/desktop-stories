//! A text report of the menus, dialogs and strings of the program, to find the command
//! and string numbers that the code uses.

use std::fmt::Write;

use da_formats::ne::{self, Id, MenuItem, Resource};

/// # Errors
/// Returns an error when the program has no NE header or a resource cannot be decoded.
pub fn resources_report(program: &[u8]) -> Result<String, ne::Error> {
    let resources = ne::resources(program)?;
    let mut report = String::new();
    let mut line = |text: String| writeln!(report, "{text}").expect("writing to a String");

    line("Numbers are decimal, with the hexadecimal value in brackets.".into());
    line("\nRESOURCES".into());
    for resource in &resources {
        line(format!(
            "  type {:<6} id {:<10} {} bytes",
            resource.kind.to_string(),
            resource.id.to_string(),
            resource.data.len()
        ));
    }
    for resource in of_kind(&resources, ne::MENU) {
        line(format!("\nMENU {}", resource.id));
        menu_lines(&ne::menu(resource.data)?, 1, &mut line);
    }
    for resource in of_kind(&resources, ne::DIALOG) {
        let dialog = ne::dialog(resource.data)?;
        line(format!(
            "\nDIALOG {}  {:?}  style {:#010x}",
            resource.id, dialog.caption, dialog.style
        ));
        for control in &dialog.controls {
            let [x, y, width, height] = control.rect;
            line(format!(
                "  {}  {:<9} style {:#010x}  at ({x}, {y}) size {width}x{height}  {}",
                number(control.id),
                control.class,
                control.style,
                match &control.text {
                    Id::Name(text) => format!("{text:?}"),
                    Id::Number(number) => format!("resource {number}"),
                }
            ));
        }
    }
    line("\nSTRINGS".into());
    for (id, text) in ne::strings(&resources)? {
        line(format!("  {}  {text:?}", number(id)));
    }
    Ok(report)
}

fn of_kind<'r, 'a>(
    resources: &'r [Resource<'a>],
    kind: u16,
) -> impl Iterator<Item = &'r Resource<'a>> {
    resources
        .iter()
        .filter(move |resource| resource.kind == Id::Number(kind))
}

fn menu_lines(items: &[MenuItem], depth: usize, line: &mut impl FnMut(String)) {
    let indent = "  ".repeat(depth);
    for item in items {
        match item.command {
            None => line(format!(
                "{indent}{:?}  (flags {:#06x})",
                item.text, item.flags
            )),
            Some(0) if item.text.is_empty() => line(format!("{indent}----")),
            Some(command) => line(format!(
                "{indent}{}  {:?}  (flags {:#06x})",
                number(command),
                item.text,
                item.flags
            )),
        }
        menu_lines(&item.items, depth + 1, line);
    }
}

fn number(value: u16) -> String {
    format!("{value:5} [{value:#06x}]")
}
