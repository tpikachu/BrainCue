//! Prints every piece of prompt copy as Markdown, straight from
//! `bc_core::answer::prompts`, for review:
//! `cargo run -p bc-core --example prompt_copy > docs/v3/results/M5-prompt-copy.md`

use bc_core::answer::prompts::{self, PromptSource, SessionContext};
use bc_core::sessions::{Scenario, SessionKind, SetupMode};
use bc_core::settings::{AnswerStructure, ResponseLength, Settings};

const ALL: [(Scenario, &str); 8] = [
    (Scenario::General, "General"),
    (Scenario::SoftwareEngineering, "Software engineering"),
    (Scenario::SystemDesign, "System design"),
    (Scenario::ProductManager, "Product or project manager"),
    (Scenario::Consultant, "Consultant"),
    (Scenario::CyberSecurity, "Cyber security"),
    (Scenario::DataScience, "Data science"),
    (Scenario::CloudEngineering, "Cloud engineering"),
];

fn ctx(kind: SessionKind, mode: SetupMode, custom: &str) -> SessionContext {
    SessionContext {
        name: "Alex Morgan".into(),
        kind,
        mode,
        scenario: Scenario::SoftwareEngineering,
        custom_prompt: custom.into(),
        company: "Acme".into(),
        position: "Backend Engineer".into(),
        settings: Settings::default(),
    }
}

fn block(s: &str) {
    println!("```text\n{}\n```\n", s.trim_end());
}

fn main() {
    println!(
        "# M5 prompt copy — draft for review (prompt version {})\n",
        prompts::PROMPT_VERSION
    );
    println!("Generated from `crates/bc-core/src/answer/prompts.rs` by `cargo run -p bc-core --example prompt_copy`. Examples use a made-up user, \"Alex Morgan\", Backend Engineer at Acme.\n");
    println!("**How it fits together:**\n- The **system prompt** is fixed for a session: the frame, the scenario style or Custom prompt, the length, structure and language, and the role. So the provider's prompt cache serves it on every question.\n- The **user prompt** carries what changes per question: the numbered sources, then the question.\n- The answer's first line is the sentence to say. The bar shows it large, then the points. Citations like [1] become the sources shown under the answer.\n");

    println!("## 1. The eight descriptions under the Scenario picker\n");
    println!("| Scenario | Description |\n| --- | --- |");
    for (s, name) in ALL {
        println!("| {name} | {} |", prompts::scenario_description(s));
    }
    println!();

    println!("## 2. The interview frame (start of every interview system prompt)\n");
    let full = ctx(SessionKind::Interview, SetupMode::Quick, "").system_prompt();
    let frame_end = full.find("STYLE — ").unwrap_or(full.len());
    block(&full[..frame_end]);

    println!("## 3. The scenario styles\n");
    for (s, name) in ALL {
        println!("### {name}\n");
        block(prompts::scenario_style(s));
    }

    println!("## 4. Custom prompt's frame (replaces the style)\n");
    let custom = ctx(
        SessionKind::Interview,
        SetupMode::Custom,
        "Answer as a staff engineer: short, direct, one metric in every answer.",
    )
    .system_prompt();
    let a = custom.find("ALEX MORGAN'S OWN").unwrap_or(0);
    let b = custom.find("LENGTH — ").unwrap_or(custom.len());
    block(&custom[a..b]);

    println!("## 5. Length variants (with the hard output cap)\n");
    for (l, name) in [
        (ResponseLength::Short, "Short"),
        (ResponseLength::Default, "Default"),
        (ResponseLength::Detailed, "Detailed"),
    ] {
        println!(
            "- **{name}** (cap {} output tokens): `{}`",
            prompts::max_output_tokens(l),
            prompts::length_rule(l)
        );
    }
    println!();
    println!("## 6. Structure variants\n");
    for (s, name) in [
        (AnswerStructure::Bullets, "Bullet points"),
        (AnswerStructure::Paragraphs, "Paragraphs"),
    ] {
        println!("- **{name}:** `{}`", prompts::structure_rule(s));
    }
    println!("\nLanguage adds one line: `LANGUAGE: write the answer in <Settings language>.`; the role adds `ROLE: <position> at <company>.`\n");

    println!("## 7. A complete interview system prompt (Software engineering, Short, Bullets, English)\n");
    block(&full);

    println!("## 8. The meeting frame (meetings have no scenario)\n");
    block(&ctx(SessionKind::Meeting, SetupMode::Quick, "").system_prompt());

    println!("## 9. The per-question user prompt\n");
    block(&prompts::user_prompt(
        "Tell me about a time you had to make a difficult technical trade-off.",
        &[
            PromptSource {
                label: "résumé".into(),
                text: "Led the move of Acme Pay's ledger from MySQL to Postgres with zero downtime.".into(),
            },
            PromptSource {
                label: "job description — the employer, not the candidate".into(),
                text: "You'll own payments services in Go and Postgres at 40k requests per second.".into(),
            },
        ],
    ));
    println!("With no matching passage, SOURCES says: `(none of the selected documents match this question)`.\n");

    println!("## 10. Prepared answers\n");
    println!(
        "**Step 1, the likeliest questions** (one request; cap {} output tokens for 30):\n",
        prompts::prepared_questions_max_tokens(30)
    );
    let (sys, user) = prompts::prepared_questions_prompt(
        &ctx(SessionKind::Interview, SetupMode::Quick, ""),
        30,
        &[PromptSource {
            label: "résumé".into(),
            text: "…".into(),
        }],
    );
    block(&sys);
    block(&user);
    println!("**Step 2, each answer** uses the same system prompt and user prompt as a live answer (sections 7 and 9), so a prepared answer reads exactly like a fresh one.\n");

    println!("## 11. Not in M5\n");
    println!("The live-coding and screenshot prompts are M6 (`prompts::screenshot_prompt()` is the seam). Live coding's spoken questions use the Software engineering style until then.");
}
