#![allow(dead_code)]
#[path = "../src/editor/mod.rs"]
mod editor;
use editor::{EditorState, model};

/// 只调用现有生产格式命令并重新解析，不修改正式实现或用户文档。
fn main() {
    let samples = [
        "Ctrl+F\n",
        "**Ctrl+F**\n",
        "*Ctrl+F*\n",
        "~~Ctrl+F~~\n",
        "`Ctrl+F`\n",
        "- **Ctrl+F**：搜索正文，上一处 / 下一处\n",
    ];
    let formats = ["bold", "italic", "strike", "code"];
    let mut checked = 0;
    let mut failures = Vec::new();
    for sample in samples {
        let original = model::parse(sample)[0].text.clone();
        let length = original.chars().count().min(7);
        for start in 0..length {
            for end in start + 1..=length {
                for format in formats {
                    let mut state = EditorState::default();
                    state.selection = Some((0, start..end));
                    let output = state.inline_command(sample, format, None).unwrap();
                    let visible = model::parse(&output)
                        .iter()
                        .map(|leaf| leaf.text.as_str())
                        .collect::<String>();
                    checked += 1;
                    if visible != original && failures.len() < 8 {
                        failures.push(format!("input={sample:?}; op={format} {start}..{end}; markdown={output:?}; visible={visible:?}; expected={original:?}"));
                    }
                }
            }
        }
    }
    println!(
        "SINGLE-FORMAT checked={checked} examples_of_text_changes={}",
        failures.len()
    );
    for failure in failures {
        println!("{failure}");
    }
    let initial = "Ctrl+F\n";
    let original = model::parse(initial)[0].text.clone();
    let mut repeated = 0;
    'outer: for first in formats {
        for second in formats {
            for a in 0..6 {
                for b in a + 1..=6 {
                    for c in 0..6 {
                        for d in c + 1..=6 {
                            let mut state = EditorState::default();
                            state.selection = Some((0, a..b));
                            let one = state.inline_command(initial, first, None).unwrap();
                            state.selection = Some((0, c..d));
                            let two = state.inline_command(&one, second, None).unwrap();
                            repeated += 1;
                            let visible = model::parse(&two)
                                .iter()
                                .map(|leaf| leaf.text.as_str())
                                .collect::<String>();
                            if visible != original {
                                println!(
                                    "REPEATED first={first} {a}..{b}; second={second} {c}..{d}; step1={one:?}; step2={two:?}; visible={visible:?}; expected={original:?}"
                                );
                                break 'outer;
                            }
                        }
                    }
                }
            }
        }
    }
    println!("REPEATED checked_until_first_failure={repeated}");
    let mut leaf = model::parse("**abc**def\n").remove(0);
    leaf.replace_text("abdef".into());
    let deleted = leaf.apply("**abc**def\n");
    println!(
        "DELETE source={deleted:?}; visible={:?}",
        model::parse(&deleted)[0].text
    );
    let mut leaf = model::parse("**Ctrl+F**tail\n").remove(0);
    leaf.replace_text("Ctrl+tail".into());
    let deleted = leaf.apply("**Ctrl+F**tail\n");
    println!(
        "DELETE-BOUNDARY original=Ctrl+Ftail; delete=F; markdown={deleted:?}; visible={:?}; expected=Ctrl+tail",
        model::parse(&deleted)[0].text
    );
    let mut growing = "Ctrl+F\n".to_owned();
    for (step, format) in ["bold", "bold", "strike", "italic", "strike"]
        .iter()
        .enumerate()
    {
        let visible = model::parse(&growing)[0].text.clone();
        let mut state = EditorState::default();
        state.selection = Some((0, 0..visible.chars().count() - 1));
        growing = state.inline_command(&growing, format, None).unwrap();
        println!(
            "GROW step={} op={format}; visible={:?}",
            step + 1,
            model::parse(&growing)[0].text
        );
    }
}
