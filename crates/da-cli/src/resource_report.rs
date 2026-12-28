//! A text report of the menus, dialogs and strings of the program, to find the command
//! and string numbers that the code uses.

use std::fmt::Write;

use da_formats::ne::{self, Id, MenuItem, Resource};
use da_formats::pe;

/// # Errors
/// Returns an error when the program is not one of a game or a resource cannot be decoded.
pub fn resources_report(program: &[u8]) -> Result<String, Box<dyn std::error::Error>> {
    let is_32_bit = pe::is_program(program);
    let resources = if is_32_bit {
        pe::resources(program)?.list
    } else {
        ne::resources(program)?
    };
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
    if !is_32_bit {
        for resource in of_kind(&resources, ne::MENU) {
            line(format!("\nMENU {}", resource.id));
            menu_lines(&ne::menu(resource.data)?, 1, &mut line);
        }
    }
    let (dialogs, strings) = if is_32_bit {
        (pe::dialogs(&resources)?, pe::strings(&resources)?)
    } else {
        (ne::dialogs(&resources)?, ne::strings(&resources)?)
    };
    for (id, dialog) in &dialogs {
        line(format!(
            "\nDIALOG {id}  {:?}  style {:#010x}",
            dialog.caption, dialog.style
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
    for (id, text) in strings {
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
