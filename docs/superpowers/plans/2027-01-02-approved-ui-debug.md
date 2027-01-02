# NativeTavern Approved UI And Debug Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Implement the approved native five-area UI and embedded-regex flow, then install an isolated debug application on the user's connected phone.

**Architecture:** Keep Rust and UniFFI as the domain/persistence boundary. Split Compose navigation, theme, browsing screens and conversation by responsibility, reusing existing editors and domain commands. Add a separate global-search command to preserve the existing search contract.

**Tech Stack:** Kotlin, Jetpack Compose Material 3, Rust, SQLite, existing Android instrumentation runner and ADB.

**Spec:** `docs/superpowers/specs/2027-01-02-native-tavern-ui-design.md` (approved by the user on 2027-01-02).

## Global Constraints

- Preserve all pre-existing uncommitted changes and existing functions/data.
- Five primary areas: 角色、故事、资料、扩展、设置. Story workbench is contextual.
- Native Android UI, existing Rust core and UniFFI; no new server or UI framework.
- New stories load enabled embedded rules by default; existing stories retain `compat.embedded` behavior.
- Debug package is `org.nativetavern.app.debug`, with a separate test package and launcher label.
- No release APK/AAB, publishing, uninstall, or application-data clearing. Stop and ask on installation failure.
- Use isolated instrumentation databases and secrets; fixtures remain test-only resources.
- Full Tavern Helper compatibility follows the UI/debug milestone and requires confirmed baseline versions before differential tests.
- The user explicitly approved implementation and debug installation. Implement in this session without another plan-approval gate.

## Review Focus

- A result targets the second match in a long story; opening and returning must preserve its exact message and search position.
- Hidden turns and unselected alternatives contain a unique phrase; neither result nor snippet may reveal it.
- A restored save points to a missing card; listing, opening and returning must remain usable.
- An old story lacks `compat.embedded`, while a new card has enabled and disabled embedded rules; opening the old story must not enable them.
- Narrow phone, large text and an open keyboard must keep navigation, composer and primary actions reachable.

## File Responsibilities

- `Navigation.kt`: typed primary areas/routes, back stack and retained browsing state.
- `Theme.kt`: semantic forest/paper colors and reading typography.
- `Ui.kt`: shared headings, empty states, search controls and existing form helpers.
- `MainActivity.kt`: activity, application shell, global import/restore dialogs and route dispatch.
- `Characters.kt`, `Stories.kt`, `Materials.kt`, `Extensions.kt`: focused browsing/management destinations.
- `Conversation.kt`: existing chat actions with reading layout and contextual workbench navigation.
- `Library.kt`, `Editors.kt`, `Studio.kt`, `Compatibility.kt`: reuse existing operations; update entry points and focused layouts.
- `TavernModel.kt`: navigation integration, global-search request, retained view state and existing domain actions.
- `src/state.rs`, `src/db.rs`, `src/lib.rs`, `src/exchange.rs`: new-story defaults, grouped visible search and discovery data.

---

### Task 1: Debug Isolation, Theme And Navigation

**Files:** Modify `android/app/build.gradle.kts`, `android/app/src/main/res/values/strings.xml`, `scripts/verify-apk.sh`, `MainActivity.kt`, `TavernModel.kt`; create `Navigation.kt`, `Theme.kt`, `Ui.kt`, `android/app/src/androidTest/java/org/nativetavern/app/NavigationTest.kt` (Kotlin files under the existing app package).

**Interfaces:**
- `AppArea`: Characters, Stories, Materials, Extensions, Settings, each with its Chinese label.
- `AppRoute`: Home, Character(id), Document(kind,item), Conversation, Workbench.
- `TavernNavigation.area`, `.route`, `.canGoBack`; `showArea(area)`, `push(route)`, `back(): Boolean`, `reset()`.
- `TavernModel.navigation` owns routes through rotation; existing `page`/`chat` accessors may bridge tests while their call sites migrate.
- `NativeTavernTheme(settings, content)` supplies the approved light/dark semantic palette and reading style.

- [ ] Add a behavioral navigation test that selects the five Chinese destinations and verifies system back from a nested story restores its source.
- [ ] Run the focused test/build to establish that the current four-area shell fails the expected destination contract.
- [ ] Add debug applicationId/version suffix and debug launcher label; update APK checks to assert the debug package while keeping the activity namespace unchanged.
- [ ] Implement typed navigation and retained browsing fields; split shared helpers and theme from MainActivity, preserving existing global dialogs.
- [ ] Build debug and test APKs and run lint. Validate the package with aapt before any installation.
- [ ] Commit only this task's reviewed paths/hunks; do not absorb unrelated user changes.

### Task 2: Search And Embedded Regex Domain Contracts

**Files:** Modify `src/state.rs`, `src/db.rs`, `src/lib.rs`, `src/exchange.rs`, `src/tests.rs`; add a focused Rust test module only if the existing test file becomes unwieldy.

**Interfaces:**
- Keep `search` unchanged for existing callers.
- Add core action `search_all { text }` returning `{ stories: [{ id, card, name, hits: [{ turn, snippet }] }], documents: [{ id, kind, name, snippet }] }`.
- `TavernModel.searchAll(text: String): JSONObject` returns the new response after a short cancellable debounce.
- `Save::new` defaults `compat.embedded` to true for new stories only when the caller has not supplied a value. Serde restore/open behavior stays unchanged.
- Import reports retain existing data and add actionable regex counts/errors.

- [ ] Add `global_search_groups_all_visible_turns_and_documents`: two visible hits in one save, a second role, matching documents, a hidden turn and an unselected matching candidate; assert exact visible IDs and no hidden text.
- [ ] Add `embedded_regex_defaults_only_for_new_saves`: assert new default true, explicit false retained, deserialized old absent/false unchanged, and disabled card rules do not execute.
- [ ] Add positive JSON/PNG/CHARX embedded-rule import/execution coverage using repository fixture-generation helpers, plus display/prompt scope assertions.
- [ ] Run the focused tests and verify failures are caused by missing `search_all`/defaults, then implement the narrow contracts.
- [ ] Run `cargo test --locked --lib` and the existing import, backup, variable and regex regression tests; no differential baseline is selected by these local fixtures.
- [ ] Commit only domain changes introduced by this task.

### Task 3: Characters, Stories And Search Return State

**Files:** Create `Characters.kt`, `Stories.kt`; modify `Library.kt`, `TavernModel.kt`, `MainActivity.kt`, `NavigationTest.kt`, `StoryTest.kt`.

**Interfaces:**
- `CharactersScreen(vm)`, `CharacterScreen(vm,id)`, `StoriesScreen(vm)` use existing import/create/export/editor operations.
- `TavernModel.open(id,focus)` pushes Conversation while retaining source route and search state.
- `TavernModel.editDocument(kind,item)` pushes Document; dismiss returns to its saved route.
- Browsing state keeps query, favorite/role filters, expanded results and list index/offset outside screen-local transient composition.

- [ ] Add an instrumentation fixture with a later message hit and a missing-card save; assert opening the exact hit, back restoring query/filters, rotation retaining state, and safe missing-card rendering.
- [ ] Run it against the existing UI and record the missing grouped-result/return-state behavior.
- [ ] Implement role covers/details, recent-story entry, empty states and associated-story counts using the approved previews; keep large editors and raw export fidelity.
- [ ] Implement story overview and grouped global results. Route documents to their editors and message hits to their exact turn.
- [ ] Verify the focused tests and debug build. Review 360 dp/dark/large-text layouts with screenshots rather than cosmetic unit tests.
- [ ] Commit only the task's implementation and behavioral tests.

### Task 4: Materials, Extensions, Settings And Regex Management

**Files:** Create `Materials.kt`, `Extensions.kt`; modify `Library.kt`, `Editors.kt`, `Compatibility.kt`, `TavernModel.kt`, `NavigationTest.kt`, `PanelTest.kt`.

**Interfaces:**
- `MaterialsScreen(vm)` manages persona/book/preset/regex categories and routes to existing editors.
- `ExtensionsScreen(vm)` lists imported and card-bound scripts/quick replies, actual grants and available runtime results.
- `EmbeddedRegexScreen(vm,card)` edits the card's rule array without dropping unknown fields; story Options owns the group switch.
- Existing `LibraryEditor`, `ExportControls`, `ScriptPanel`, `Options`, and formal core writes remain the operation boundary.

- [ ] Add behavior assertions that card-bound regex counts/rules appear, card-disabled rules stay disabled, the new-story switch starts enabled, and an existing story's switch retains its saved value.
- [ ] Verify the current UI lacks the expected destinations/management flow.
- [ ] Implement category lists and source labels, embedded-rule detail/edit controls and explanatory save impact. Use existing rule fields and core validation.
- [ ] Reorganize settings into connection, reading and data groups; retain every existing backup/restore/semantic-search/migration action and persist new reading settings compatibly.
- [ ] Implement truthful extension states and permission/runtime entry points without claiming new Helper interfaces or silently changing the bridge's context visibility.
- [ ] Run the relevant navigation, editor, panel and regex checks, debug build and lint; commit only new task changes.

### Task 5: Reading, Workbench And Existing Story Behavior

**Files:** Create `Conversation.kt`; modify `MainActivity.kt`, `Studio.kt`, `Compatibility.kt`, `Theme.kt`, `StoryTest.kt`, `VariableTest.kt`.

**Interfaces:**
- `Conversation(vm)` retains all existing story operations and uses `navigation.push(AppRoute.Workbench)` for tools.
- `Studio(vm)` remains the workbench, with return routed through the saved conversation entry.
- Display regex output continues through `messageHtml`, `InlinePanel` and the existing authorization flow.

- [ ] Extend navigation/story checks to cover workbench return, draft retention, candidate switching and opening a display-regex-generated panel without automatic execution.
- [ ] Implement full-width readable assistant prose, restrained user-message styling, grouped per-message actions and a keyboard-safe composer while preserving generation, queue, retries, bookmarks, hide, delete and branching.
- [ ] Organize workbench sections for request, memory/timeline, world, EC state and panels; retain source links, corrections, locks and append-only history.
- [ ] Run story/variable/panel regressions. Check compact width, landscape and large text with UI bounds/screenshots; repair any inaccessible controls.
- [ ] Commit this task's changes after review.

### Task 6: Review, Debug Installation And Real Device Verification

**Files:** Update `README.md`, `docs/ui-design.md`, `docs/compatibility.md`, relevant test selectors and this plan's results; preserve unrelated documentation edits.

**Interfaces:**
- App APK: `android/app/build/outputs/apk/debug/app-debug.apk`, package `org.nativetavern.app.debug`.
- Instrumentation APK: debug test output, isolated runner `org.nativetavern.app.IsolatedRunner`; app/test databases remain separate from the user's original application.

- [ ] Run `cargo test --locked --lib`, debug application/test assembly, `lintDebug` and `scripts/verify-apk.sh` with the located toolchain. Repeat only checks affected by fixes.
- [ ] Perform an independent final implementation review using the applicable review skill, fix substantive findings and run focused regression checks.
- [ ] Verify the final APK contains no fixture assets and reports the debug package and debuggable flag. Correct obsolete uninstall advice in the touched documentation.
- [ ] Install the debug APK with `adb -s TTNDU20424009434 install -r ...`; stop on any install failure. Do not uninstall or clear data.
- [ ] Install the separate test APK and invoke instrumentation directly if Gradle's connected flow would perform cleanup; verify isolated test paths first.
- [ ] Launch the debug app, confirm empty first-run data, inspect native screenshots and exercise the new navigation, search, reading, regex and settings flows with isolated test data only.
- [ ] Recheck that the original package is still installed and debug runs alongside it. Present the installed result and any concrete limitations to the user for experience acceptance.
- [ ] Keep full Tavern Helper compatibility as the next active milestone; ask for required version/sample information before that design/testing step. No release packaging or publication.

## Toolchain And Execution Notes

- Cargo/rustup: `/home/user/.cargo/bin/`.
- JDK: `/home/user/.local/share/nt-build/jdk`.
- Gradle: `/home/user/.local/share/nt-build/gradle-8.11.1/bin/gradle`.
- Android SDK: `/home/user/Android/Sdk`; ADB is in `platform-tools/`.
- Existing native libraries and UniFFI Kotlin bindings are present; regenerate native artifacts when Rust changes require it.
- Initial tracked workspace changes are recorded in `/tmp/nativetavern-before-ui.patch`; preserve the original untracked editor/test files and old design/plan as well.
- Execution is native in the current session because tasks share existing files and the workspace contains user edits; the final review remains independent.

## Plan Self-Review

All approved spec sections map to the six tasks above. Search/hidden-candidate/missing-card cases are owned by Tasks 2–3; old/new embedded behavior by Tasks 2 and 4; narrow-screen and keyboard reachability by Tasks 5–6. Full Helper adaptation is explicitly a subsequent milestone, not an unimplemented claim in this UI delivery.
