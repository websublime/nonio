//! Every prompt against fixed output on the same input (`tests/fixtures/prompts`).

mod common;

use std::fs;

use common::*;
use nonio_core::format::View;
use nonio_core::parse_map;
use nonio_server::prompts::*;
use pretty_assertions::assert_eq;
use serde_json::Value;

fn golden(name: &str) -> String {
    fs::read_to_string(fixtures().join(format!("prompts/{name}.txt"))).unwrap()
}

fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn the_maker_prompt_is_the_recorded_one() {
    let p =
        maker_prompt("What happens when a patient converts?", "Ways in (entry points):\n  - route POST /x → a.ts#b\n");
    assert_eq!(p, golden("maker"));
}

#[test]
fn the_repair_prompts_are_the_recorded_ones() {
    assert_eq!(
        shape_repair_prompt(&strings(&["nodes: Required", "edges.0.from: Expected string"])),
        golden("shape-repair")
    );
    assert_eq!(patch_repair_prompt(&strings(&["edge e9 goes to a box that does not exist"])), golden("patch-repair"));
}

fn broken() -> (nonio_core::CodeMap, nonio_core::CheckReport, tempfile::TempDir) {
    let raw: Value =
        serde_json::from_str(&fs::read_to_string(fixtures().join("prompts/broken.map.json")).unwrap()).unwrap();
    let map = parse_map(&raw).unwrap();
    let root = copy_care_app();
    let report = check_map(&map, root.path());
    (map, report, root)
}

#[test]
fn the_evidence_repair_prompt_is_the_recorded_one_with_and_without_suggested_names() {
    let (_, report, _root) = broken();
    let symbols_in = |file: &str| -> Vec<String> {
        if file.ends_with("routes.ts") {
            strings(&["convertPatient", "listPatients", "router.convert"])
        } else {
            vec![]
        }
    };
    assert_eq!(evidence_repair_prompt(&report, Some(&symbols_in)), golden("evidence-repair"));
    assert_eq!(evidence_repair_prompt(&report, None), golden("evidence-repair-plain"));
}

#[test]
fn the_answer_prompts_are_the_recorded_ones() {
    let root = copy_care_app();
    let map = care_map();
    let report = check_map(&map, root.path());
    let selection = vec![SelectionLine { id: map.nodes[0].id.clone(), label: map.nodes[0].name.clone() }];
    let earlier = vec![EarlierTurn { question: "Why?".into(), concept: "Because nothing listens.".into() }];
    let others = vec![OtherMap { id: "other".into(), question: "How do invoices work?".into() }];
    assert_eq!(
        quick_answer_prompt(&map, &report, &selection, "Where is the email sent?", "1 | a\n2 | b", &earlier, &others),
        golden("quick-answer")
    );
    assert_eq!(quick_answer_prompt(&map, &report, &[], "Where?", "", &[], &[]), golden("quick-answer-bare"));
    assert_eq!(
        explainer_prompt(&map, &report, &selection, "Where is the email sent?", "The job code.", false, &earlier),
        golden("explainer")
    );
    assert_eq!(explainer_prompt(&map, &report, &[], "How do invoices work?", "", true, &[]), golden("explainer-words"));

    let mut journey = map.clone();
    journey.view = Some(View::Journey);
    let jr = check_map(&journey, root.path());
    assert_eq!(
        explainer_prompt(&journey, &jr, &[], "What does the person see?", "", false, &[]),
        golden("explainer-journey")
    );

    let (bmap, breport, _b) = broken();
    assert_eq!(explainer_prompt(&bmap, &breport, &[], "Is it right?", "", false, &[]), golden("explainer-broken"));
}

// Prompt tests (arrows, branches, routes, timeline, journeys), on the rules themselves.

#[test]
fn tells_the_maker_a_label_reads_from_the_box_it_leaves_and_to_say_who_does_the_next_step() {
    let rules = MAP_RULES.join("\n");
    assert!(rules.contains("\"<from box> <label> <to box>\""));
    assert!(rules.contains("say who or what sets it off"));
}

#[test]
fn ways_through_are_a_shared_rule_before_the_sections_for_particular_kinds_of_map() {
    let p = maker_prompt("q", "");
    let at = |s: &str| p.find(s).unwrap_or_else(|| panic!("{s}"));
    assert!(at("## Ways through") < at("## When the answer is parties taking turns"));
    assert!(at("## Ways through") < at("## When the question is about what a person sees"));
    let e = explainer_prompt(&care_map(), &empty_report(), &[], "q", "", false, &[]);
    assert!(e.contains("## Ways through"));
}

fn empty_report() -> nonio_core::CheckReport {
    let root = copy_care_app();
    check_map(&care_map(), root.path())
}

#[test]
fn an_inventory_s_prompt_is_the_answer_prompt_with_only_the_size_rules_changed() {
    let (q, hints) = ("Show me every table", "Ways in (entry points):\n  - route POST /x → a.ts#b\n");
    let answer = maker_prompt_for(q, hints, Scope::Answer);
    assert_eq!(answer, maker_prompt(q, hints));
    let inventory = maker_prompt_for(q, hints, Scope::Inventory);
    let (a, i): (Vec<&str>, Vec<&str>) = (answer.lines().collect(), inventory.lines().collect());
    assert_eq!(a.len(), i.len());
    let changed: Vec<(&str, &str)> = a.iter().zip(&i).filter(|(x, y)| x != y).map(|(x, y)| (*x, *y)).collect();
    let was: Vec<String> = changed.iter().map(|c| c.0.chars().take(20).collect()).collect();
    assert_eq!(was, ["- 2–6 `areas` named ", "- Aim for 6–8 boxes ", "- When the answer is", "- Before returning, "]);
    assert!(changed[1].1.contains(&format!("up to {INVENTORY_MAX_NODES} boxes")));
    assert!(!inventory.contains("12 is a hard ceiling"));
}

#[test]
fn a_container_map_s_prompt_is_the_answer_prompt_with_the_container_rules_added() {
    let (q, hints) = ("How is the shop put together?", "Ways in (entry points):\n  - route POST /x → a.ts#b\n");
    let answer = maker_prompt_for(q, hints, Scope::Answer);
    let containers = maker_prompt_for(q, hints, Scope::Containers);
    // The answer's lines, with three of the map rules changed, then the container rules after the map rules.
    let block = CONTAINER_RULES.join("\n");
    assert!(containers.contains(&format!("\n\n{block}\n\n")), "{containers}");
    let without = containers.replace(&format!("{block}\n\n"), "");
    let (a, c): (Vec<&str>, Vec<&str>) = (answer.lines().collect(), without.lines().collect());
    assert_eq!(a.len(), c.len());
    let changed: Vec<(&str, &str)> = a.iter().zip(&c).filter(|(x, y)| x != y).map(|(x, y)| (*x, *y)).collect();
    let was: Vec<String> = changed.iter().map(|c| c.0.chars().take(20).collect()).collect();
    assert_eq!(was, ["- It follows what ha", "- Aim for 6–8 boxes ", "- Before returning, "]);
    assert!(changed[1].1.contains(&format!("up to {CONTAINERS_MAX_NODES}")));
    assert!(containers.contains(r#"Set `"view": "containers"`"#));
    // What the framework does on its own is `then`: no code shows it.
    assert!(containers.contains("registering with a service registry"));
    assert!(containers.contains("`imports` when it cites the SDK's import"));
}

#[test]
fn a_context_map_s_prompt_is_the_answer_prompt_with_the_context_rules_added() {
    let (q, hints) =
        ("Who uses the shop and what does it talk to?", "Ways in (entry points):\n  - route POST /x → a.ts#b\n");
    let answer = maker_prompt_for(q, hints, Scope::Answer);
    let context = maker_prompt_for(q, hints, Scope::Context);
    let block = CONTEXT_RULES.join("\n");
    assert!(context.contains(&format!("\n\n{block}\n\n")), "{context}");
    let without = context.replace(&format!("{block}\n\n"), "");
    let (a, c): (Vec<&str>, Vec<&str>) = (answer.lines().collect(), without.lines().collect());
    assert_eq!(a.len(), c.len());
    let changed: Vec<(&str, &str)> = a.iter().zip(&c).filter(|(x, y)| x != y).map(|(x, y)| (*x, *y)).collect();
    let was: Vec<String> = changed.iter().map(|c| c.0.chars().take(20).collect()).collect();
    assert_eq!(was, ["- It follows what ha", "- Aim for 6–8 boxes ", "- Before returning, "]);
    assert!(changed[1].1.contains(&format!("up to {CONTEXT_MAX_NODES}")));
    assert!(context.contains(r#"Set `"view": "context"`"#));
    assert!(context.contains("at the `services:` line of the compose file"));
    assert!(!context.contains("This map is a container diagram"));
}

#[test]
fn a_docs_map_s_prompt_is_the_answer_prompt_with_the_doc_rules_added() {
    let (q, hints) = ("Which code does the guide point to?", "Ways in (entry points):\n  - route POST /x → a.ts#b\n");
    let answer = maker_prompt_for(q, hints, Scope::Answer);
    let docs = maker_prompt_for(q, hints, Scope::Docs);
    // Every line of the answer prompt is still there, in order; the only lines added are the doc rules.
    let added: Vec<&str> = {
        let mut rest = answer.lines().peekable();
        docs.lines().filter(|l| rest.next_if_eq(l).is_none()).collect()
    };
    let mut want: Vec<&str> = DOC_RULES.to_vec();
    want.push("");
    assert_eq!(added, want);
    let at = |s: &str| docs.find(s).unwrap_or_else(|| panic!("{s}"));
    assert!(at("## This map draws the documentation") < at("## Ways through"));
    assert!(docs.contains("`<file>#<anchor>`") && docs.contains("is `imports`"));
    assert!(!answer.contains("documentation next to the code"));
}
