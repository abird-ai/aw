// Actual shipping renderer, invented data. No owner, provider, Git scan or PTY
// is attached; exporting frames never upgrades the design into runtime proof.
mod ux_v15_native {
    use super::*;
    use unicode_width::UnicodeWidthStr;

    fn fixture(scene: &str, theme: aw::config::ThemeMode) -> Ui {
        let mut ui = model();
        ui.ui_config.theme = theme;
        ui.snapshot.session_title = Some("UX fixture".into());
        ui.snapshot.status = "Invented visual fixture · no execution".into();
        ui.snapshot.turns = Arc::new(vec![turn_with_trace(
            "Review the exact source.\nUnicode: 界 · cafe\u{301} · 👩‍💻",
            "This is the existing native Agent projection.\n\nNo provider or Tool was invoked.",
            aw::conversation::Outcome::Completed,
            None,
            None,
        )]);
        match scene {
            "review" => ui.activate_control(Control::Review(ui.group())),
            "agent" => {}
            "activity" => ui.open(Target::Activity),
            "settings" => ui.open(Target::Settings),
            "sessions-tree" => ui.open(Target::SessionTree),
            "file" => ui.open(Target::File {
                scope_id: ScopeId::launch(),
                path: "src/fixture.rs".into(),
            }),
            "palette" => ui.open_palette(),
            "tabs-overflow" => {
                ui.open(Target::Help);
                ui.open(Target::Settings);
                for path in ["src/fixture.rs", "crates/very-long-unicode-界/file.rs"] {
                    ui.open(Target::File {
                        scope_id: ScopeId::launch(),
                        path: path.into(),
                    });
                }
            }
            "split" => {
                ui.apply(Action::SplitGroup {
                    pane: ui.group(),
                    side: Side::Right,
                });
                ui.open(Target::File {
                    scope_id: ScopeId::launch(),
                    path: "src/fixture.rs".into(),
                });
            }
            "stale-terminal" => ui.open(Target::Terminal {
                terminal: "absent-fixture".into(),
            }),
            _ => panic!("unknown visual fixture"),
        }
        ui.files.insert(
            "src/fixture.rs".into(),
            "// Invented, read-only visual fixture\nfn main() {\n    println!(\"界 · café\");\n}\n"
                .into(),
        );
        ui.file_lines.insert(
            "src/fixture.rs".into(),
            Arc::new(
                ui.files[&FileKey::from("src/fixture.rs")]
                    .lines()
                    .map(str::to_owned)
                    .collect(),
            ),
        );
        ui
    }

    fn text(buffer: &ratatui::buffer::Buffer) -> String {
        (0..buffer.area.height)
            .map(|y| {
                let mut row = String::new();
                let mut next = 0;
                for x in 0..buffer.area.width {
                    if x < next {
                        continue;
                    }
                    let symbol = buffer[(x, y)].symbol();
                    row.push_str(symbol);
                    next = x.saturating_add(UnicodeWidthStr::width(symbol).max(1) as u16);
                }
                row
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn paint(ui: &mut Ui, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| ui.draw(frame)).unwrap();
        text(terminal.backend().buffer())
    }

    fn click(ui: &mut Ui, target: Control) {
        let region = ui
            .hit_regions
            .iter()
            .find(|region| matches!(region.hit, Hit::Control(control) if control == target))
            .expect("visible control");
        let hit = ui
            .hit_regions
            .iter()
            .rev()
            .find(|item| rect_contains(item.area, (region.area.x, region.area.y)))
            .unwrap();
        assert!(
            matches!(hit.hit, Hit::Control(control) if control == target),
            "obscured {target:?}"
        );
        ui.activate_control(target);
    }

    #[test]
    fn dashboard_progress_uses_one_completed_public_answer_and_follows_the_branch() {
        use aw::conversation::Outcome;
        let mut ui = fixture("agent", aw::config::ThemeMode::Dark);
        let mut snapshot = ui.snapshot.clone();
        let answer = "Changes below.\n\n## Summary\nBuild ready.\n\n## Todo\n- [x] Compile\n- [ ] Test the editor";
        let other = "## Summary\nNot evidence\n## Todo\n- [x] Publish";
        let mut turns = vec![
            turn_with_trace("Request", answer, Outcome::Completed, None, None),
            turn_with_trace(
                other,
                &format!("```md\n{other}\n```"),
                Outcome::Completed,
                None,
                Some(other),
            ),
            turn_with_trace("Later", other, Outcome::Failed, None, None),
        ];
        turns[1].id = 2;
        turns[2].id = 3;
        snapshot.turns = Arc::new(turns);
        ui.set_snapshot(snapshot);
        let draft = ui.draft.clone();
        ui.activate_control(Control::Dashboard(ui.group()));
        for (width, height) in [(160, 45), (105, 32), (80, 24)] {
            let screen = paint(&mut ui, width, height);
            assert!(
                screen.contains("1/2 done") && screen.contains("Summary · Turn 1"),
                "{screen}"
            );
        }
        click(&mut ui, Control::Progress);
        let screen = paint(&mut ui, 80, 24);
        assert!(
            screen.contains("[ ] Test the editor") && !screen.contains("Publish"),
            "{screen}"
        );
        let mut next = ui.snapshot.clone();
        next.generation += 1;
        next.branch_id = Some("another".into());
        next.turns = Arc::new(Vec::new());
        ui.set_snapshot(next);
        let screen = paint(&mut ui, 80, 24);
        assert!(screen.contains("No recent Agent report") && !screen.contains("Test the editor"));
        assert_eq!(ui.draft, draft);
        ui.draft.set("unfinished").unwrap();
        ui.activate_control(Control::DraftProgress(ui.group()));
        assert_eq!(ui.draft.text(), "unfinished");
        ui.draft.set(String::new()).unwrap();
        ui.activate_control(Control::DraftProgress(ui.group()));
        assert!(ui.input && ui.draft.text().contains("## Todo") && ui.jobs.is_empty());
    }

    #[test]
    fn dashboard_borrows_the_conversation_and_projects_only_factual_tool_metadata() {
        use aw_agent_core::{ToolCall, ToolEffect, ToolOutput, ToolRecord, ToolStatus};
        let mut ui = fixture("agent", aw::config::ThemeMode::Dark);
        let group = ui.group();
        Arc::make_mut(&mut ui.snapshot.turns)[0]
            .tool_records
            .push(ToolRecord {
                call: ToolCall {
                    id: "1".into(),
                    name: "check".into(),
                    arguments: serde_json::json!({"command": "private argument"}),
                },
                authored: None,
                effect: ToolEffect::Process,
                execution_site: "fixture-site".into(),
                status: ToolStatus::Succeeded,
                output: Some(ToolOutput::error("private output")),
            });
        let layout = ui.layout.clone();
        let draft = ui.draft.clone();
        paint(&mut ui, 160, 45);
        click(&mut ui, Control::Dashboard(group));
        for (w, h) in [(160, 45), (80, 24)] {
            let overview = paint(&mut ui, w, h);
            assert!(overview.contains("Overview") && overview.contains("Code review"));
            assert!(overview.contains("1 issue") && overview.contains("Turn 1"));
            assert!(ui.can_submit && ui.jobs.is_empty() && ui.terminal_pool.is_none());
            assert_eq!(ui.layout, layout);
            assert_eq!(ui.draft, draft);
        }
        click(&mut ui, Control::Review(group));
        assert!(ui.reviewing(group) && !ui.overview(group));
        paint(&mut ui, 160, 45);
        click(&mut ui, Control::Dashboard(group));
        assert!(!ui.reviewing(group) && ui.overview(group));
        paint(&mut ui, 160, 45);
        click(&mut ui, Control::Activity);
        let activity = paint(&mut ui, 105, 32);
        assert!(
            activity.contains("failed")
                && activity.contains("check")
                && activity.contains("fixture-site")
        );
        assert!(!activity.contains("private"));
        assert!(!ui.can_submit && !ui.overview(group));
        let mut running = ui.snapshot.turns[0].tool_records[0].clone();
        running.status = ToolStatus::Running;
        running.output = None;
        ui.snapshot.busy = true;
        ui.snapshot.generation += 1;
        ui.snapshot.live_tools.push(running);
        let activity = paint(&mut ui, 105, 32);
        assert!(activity.contains("Running check · fixture-site") && !activity.contains("private"));
        assert_eq!(ui.draft, draft);
    }

    #[test]
    fn review_reflows_exact_tabs_preserving_draft_focus_and_terminal_geometry() {
        let mut ui = model();
        let group = ui.group();
        let agent = ui.layout.active(group).unwrap().id;
        ui.apply(Action::Open {
            group,
            target: Target::Diff {
                review: "fixture-review".into(),
            },
            pinned: false,
        });
        let diff = ui.layout.active(group).unwrap().id;
        ui.open(Target::Terminal {
            terminal: "fixture-terminal".into(),
        });
        let pty = ui.layout.active(group).unwrap().id;
        ui.activate_control(Control::Slot(group, ReviewSlot::Agent));
        ui.draft.left();
        let draft = ui.draft.clone();
        let layout = ui.layout.clone();
        let wide = paint(&mut ui, 160, 45);
        assert!(wide.contains("Review no longer cached"));
        assert!(wide.contains("Terminal not live in this owner"));
        let agent_area = ui.selectable_views[&agent].area;
        let diff_area = ui.selectable_views[&diff].area;
        let terminal = ui.terminal_areas[&pty];
        assert_eq!(agent_area.right() + 1, diff_area.x);
        assert_eq!(terminal.x, diff_area.x);
        assert!(agent_area.bottom() > diff_area.bottom());
        assert_eq!(terminal.right(), diff_area.right());
        assert!(terminal.y > diff_area.bottom());
        assert_eq!(
            ui.terminal_sizes()["fixture-terminal"],
            (terminal.height - 1, terminal.width)
        );
        ui.scroll_hit(Some(Hit::Control(Control::FocusTab(pty))), false);
        assert_eq!(ui.terminal_scroll[&pty], WHEEL_ROWS);
        assert!(ui.input && ui.can_submit);
        click(&mut ui, Control::ZoomTab(agent));
        let maximized = paint(&mut ui, 160, 45);
        assert!(maximized.contains("Restore") && maximized.contains("Sessions"));
        assert!(ui.terminal_sizes().is_empty());
        assert!(!ui.selectable_views.contains_key(&diff));
        click(&mut ui, Control::ZoomTab(agent));
        let medium = paint(&mut ui, 105, 32);
        assert!(medium.contains("Sessions") && medium.contains("2 panes hidden"));
        assert_eq!(ui.layout, layout);
        assert!(ui.terminal_sizes().is_empty());
        click(&mut ui, Control::Slot(group, ReviewSlot::Diff));
        let narrow = paint(&mut ui, 80, 24);
        assert!(!narrow.contains("Sessions"));
        assert!(narrow.contains("Review no longer cached"));
        assert_eq!(ui.layout.active(group).unwrap().id, diff);
        assert!(!ui.can_submit && !ui.selectable_views.contains_key(&agent));
        click(&mut ui, Control::Slot(group, ReviewSlot::Tests));
        paint(&mut ui, 80, 24);
        assert_eq!(ui.terminal_sizes()["fixture-terminal"].1, 80);
        assert_eq!(ui.layout.active(group).unwrap().id, pty);
        click(&mut ui, Control::Slot(group, ReviewSlot::Agent));
        paint(&mut ui, 160, 45);
        assert_eq!(ui.terminal_areas[&pty], terminal);
        assert_eq!(ui.selectable_views[&agent].area, agent_area);
        assert_eq!(ui.terminal_scroll[&pty], WHEEL_ROWS);
        assert_eq!(ui.layout, layout);
        assert_eq!(ui.draft, draft);
        assert!(ui.input && ui.can_submit);
        assert!(ui.terminal_pool.is_none() && !ui.terminal_pending && ui.jobs.is_empty());
    }

    #[test]
    fn reading_anchor_survives_rewrap_full_page_clamp_and_composer_growth() {
        let mut ui = model();
        ui.activate_control(Control::Review(ui.group()));
        let agent = ui.layout.active(ui.group()).unwrap().id;
        let answer = (0..700)
            .map(|n| format!("word{n:04}"))
            .collect::<Vec<_>>()
            .join(" ");
        ui.snapshot.turns = Arc::new(vec![turn_with_trace(
            "Read this",
            &answer,
            aw::conversation::Outcome::Completed,
            None,
            Some(&answer),
        )]);
        paint(&mut ui, 160, 45);
        assert!(ui.scroll[&agent].is_following_end());
        ui.scroll_home();
        ui.scroll_by(40);
        paint(&mut ui, 160, 45);
        let top = ui.selectable_views[&agent].lines[0].clone();
        let word = top
            .split_whitespace()
            .find(|s| s.starts_with("word"))
            .unwrap();
        click(&mut ui, Control::ZoomTab(agent));
        paint(&mut ui, 160, 35);
        assert!(ui.selectable_views[&agent].lines[0].contains(word));
        assert!(ui.scroll[&agent].offset() < 40);
        paint(&mut ui, 200, 100);
        assert_eq!(ui.scroll[&agent].offset(), 0, "the whole passage fits");
        ui.draft.set("first\nsecond\n").unwrap();
        ui.snapshot.busy = true;
        click(&mut ui, Control::ZoomTab(agent));
        paint(&mut ui, 160, 45);
        assert_eq!(ui.selectable_views[&agent].lines[0], top);
        assert_eq!(ui.scroll[&agent].offset(), 40);
        let composer = ui
            .hit_regions
            .iter()
            .find(|r| matches!(r.hit, Hit::Composer(_)))
            .unwrap()
            .area;
        assert_eq!(composer.height, 3 + 2 + 1);
        ui.scroll_end();
        paint(&mut ui, 80, 24);
        assert!(ui.scroll[&agent].is_following_end());
        assert!(ui.selectable_views[&agent]
            .lines
            .join(" ")
            .contains("word0699"));
    }

    #[test]
    fn review_breakout_pins_only_the_preview_and_returns_to_the_agent() {
        let mut ui = model();
        let group = ui.group();
        let agent = ui.layout.active(group).unwrap().id;
        ui.apply(Action::Open {
            group,
            target: Target::Diff {
                review: "selected".into(),
            },
            pinned: false,
        });
        let diff = ui.layout.active(group).unwrap().id;
        let count = ui.layout.tabs.len();
        ui.activate_control(Control::Review(group));
        paint(&mut ui, 160, 45);
        let choice = ui.palette_items("!Dashboard");
        assert!(choice.iter().any(
            |item| matches!(item.target, PaletteTarget::Control(Control::Review(id)) if id == group)
        ));
        assert!(ui.palette_items(">resize").iter().any(|item| matches!(
            item.target,
            PaletteTarget::Control(Control::Resize(Split::Terminal, _))
        )));
        click(&mut ui, Control::OpenTab(diff));
        assert!(ui.layout.tabs[&diff].pinned && !ui.reviewing(group));
        assert_eq!(ui.layout.tabs.len(), count);
        ui.apply(Action::CloseTab { group, tab: diff });
        assert!(ui.reviewing(group));
        assert_eq!(ui.layout.active(group).unwrap().id, agent);
        assert!(ui.jobs.is_empty() && ui.git.reviews.is_empty());
    }

    #[test]
    fn review_drag_targets_the_painted_divider_and_empty_actions_only_offer_work() {
        let mut ui = model();
        let layout = ui.layout.clone();
        let group = ui.group();
        let plain = paint(&mut ui, 160, 45);
        assert!(!plain.contains("Review") && !plain.contains("Browse Git changes"));
        let preset = ui
            .palette_items("!Dashboard")
            .into_iter()
            .find(|item| item.label == "Dashboard · Code review")
            .unwrap();
        let PaletteTarget::Control(control) = preset.target else {
            panic!("expected a layout action")
        };
        ui.activate_control(control);
        assert!(ui.reviewing(group));
        ui.activate_control(control);
        assert!(!ui.reviewing(group));
        ui.activate_control(control);
        let wide = paint(&mut ui, 160, 45);
        assert!(wide.contains("Browse Git changes") && wide.contains("Start a terminal…"));
        for split in [Split::Documents, Split::Terminal] {
            let (start, span, axis) = ui
                .hit_regions
                .iter()
                .find_map(|region| match region.hit {
                    Hit::Divider {
                        split: actual,
                        span,
                        axis,
                    } if split == actual => Some((
                        if axis == Axis::Columns {
                            region.area.x
                        } else {
                            region.area.y
                        },
                        span,
                        axis,
                    )),
                    _ => None,
                })
                .unwrap();
            ui.resize_drag = Some(ResizeDrag {
                split,
                axis,
                start,
                span,
                applied: 0,
            });
            ui.resize_to(start + 2);
            ui.resize_drag = None;
            paint(&mut ui, 80, 24);
            paint(&mut ui, 160, 45);
            let after = ui.hit_regions.iter().find(|region| matches!(region.hit, Hit::Divider { split: actual, .. } if actual == split)).unwrap().area;
            assert_eq!(
                if axis == Axis::Columns {
                    after.x
                } else {
                    after.y
                },
                start + 2
            );
        }
        click(&mut ui, Control::StartPicker);
        assert_eq!(ui.palette.as_ref().unwrap().text(), ">terminal-start");
        assert!(!ui.terminal_pending && ui.terminal_pool.is_none() && ui.jobs.is_empty());
        assert_eq!(ui.layout, layout);
    }

    #[test]
    fn ux_v15_native_gallery_preserves_identity_and_resize_state() {
        let output = std::env::var_os("AW_UX_NATIVE_OUTPUT").map(PathBuf::from);
        if let Some(path) = &output {
            std::fs::create_dir_all(path).unwrap();
        }
        let mut manifest = Vec::new();
        for (theme_name, theme) in [
            ("dark", aw::config::ThemeMode::Dark),
            ("light", aw::config::ThemeMode::Light),
            ("system", aw::config::ThemeMode::System),
        ] {
            for scene in [
                "review",
                "agent",
                "activity",
                "settings",
                "sessions-tree",
                "file",
                "palette",
                "tabs-overflow",
                "split",
                "stale-terminal",
            ] {
                let mut ui = fixture(scene, theme);
                let layout = ui.layout.clone();
                let draft = ui.draft.text().to_owned();
                let turns = ui.snapshot.turns.clone();
                assert!(ui.terminal_pool.is_none());
                assert!(ui.jobs.is_empty());
                for (width, height) in [(80, 24), (100, 30), (120, 40), (160, 45), (200, 60)] {
                    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
                    terminal.draw(|frame| ui.draw(frame)).unwrap();
                    let buffer = terminal.backend().buffer();
                    let painted = text(buffer);
                    assert_eq!(painted.lines().count(), usize::from(height));
                    assert!(painted
                        .lines()
                        .all(|row| UnicodeWidthStr::width(row) == usize::from(width)));
                    assert_eq!(ui.layout, layout, "paint/resize changed target identity");
                    assert_eq!(ui.draft.text(), draft);
                    assert!(Arc::ptr_eq(&ui.snapshot.turns, &turns));
                    assert!(ui.jobs.is_empty(), "paint scheduled background work");
                    for region in &ui.hit_regions {
                        assert!(region.area.right() <= width && region.area.bottom() <= height);
                    }
                    if scene == "palette" {
                        assert!(painted.contains("Command Palette"));
                    }
                    if matches!(scene, "file" | "split") {
                        assert!(painted.contains("fn main()"));
                    }
                    if scene == "sessions-tree" {
                        assert!(painted.contains("boundaries can fork."));
                        assert!(painted.contains("never runs recorded tools."));
                    }
                    if scene == "stale-terminal" {
                        assert!(painted.contains("Terminal not live in this owner"));
                    }
                    let name = format!("{scene}-{theme_name}-{width}x{height}");
                    let cells = buffer
                        .content
                        .iter()
                        .map(|cell| {
                            (
                                cell.symbol(),
                                format!("{:?}", cell.fg),
                                format!("{:?}", cell.bg),
                                format!("{:?}", cell.modifier),
                                UnicodeWidthStr::width(cell.symbol()),
                            )
                        })
                        .collect::<Vec<_>>();
                    let hits = ui
                        .hit_regions
                        .iter()
                        .map(|region| {
                            serde_json::json!({
                                "x": region.area.x, "y": region.area.y,
                                "width": region.area.width, "height": region.area.height,
                                "target": format!("{:?}", region.hit),
                            })
                        })
                        .collect::<Vec<_>>();
                    if let Some(path) = &output {
                        std::fs::write(path.join(format!("{name}.txt")), format!("{painted}\n"))
                            .unwrap();
                        let frame = serde_json::json!({
                            "schema": "aw-native-ui-proof-v1", "scene": scene, "theme": theme_name,
                            "width": width, "height": height, "cells": cells, "hits": hits,
                            "evidence": "shipping ratatui Ui::draw/TestBackend; invented data; no live owner, provider or PTY",
                        });
                        std::fs::write(
                            path.join(format!("{name}.json")),
                            serde_json::to_vec(&frame).unwrap(),
                        )
                        .unwrap();
                    }
                    manifest.push(name);
                }
                // Return to the initial size on the SAME Ui, with no lost focus,
                // layout, input draft or accepted conversation reference.
                let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
                terminal.draw(|frame| ui.draw(frame)).unwrap();
                assert_eq!(ui.layout, layout);
                assert_eq!(ui.draft.text(), draft);
                assert!(Arc::ptr_eq(&ui.snapshot.turns, &turns));
            }
        }
        assert_eq!(manifest.len(), 150);
        if let Some(path) = &output {
            std::fs::write(
                path.join("manifest.json"),
                serde_json::to_vec_pretty(&manifest).unwrap(),
            )
            .unwrap();
        }
    }
}
