# NativeTavern UI Redesign Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Rework the Android interface into a role-centered five-area app with cross-role archive search, preserved return state, readable chat, and clear workbench and extension management.

**Architecture:** Keep Rust as the domain and persistence core, accessed through the existing UniFFI API. Compose owns screen layout and navigation state. Search can use current database indexes, with only the minimal core response change needed to expose every visible story hit and library item.

**Tech Stack:** Kotlin, Jetpack Compose Material 3, Android instrumentation tests, Rust and SQLite through UniFFI.

**Spec:** `docs/ui-design.md`

## Global Constraints

- Retain the Rust core and UniFFI boundary.
- Use five primary areas named 角色、故事、资料、扩展、设置.
- Search visible story messages, character profiles, worldbooks, presets, and extension names across roles.
- Hidden story messages must not appear in search results.
- Opening a result must land on its story message or document editor. Returning must preserve query, filters, and scroll position.
- Keep existing import, chat, branching, state workbench, extension permissions, backup, and migrations working.
- Preserve all pre-existing uncommitted workspace changes.
- Do not build or publish a release package.
- Use native controls, at least 48 dp touch targets, Material semantic colors, light and dark themes, and accessible icon labels.

## Review Focus

- A user opens a result from a later match in a long save. The exact turn must be focused, not only the first match.
- A hidden message contains a unique search phrase. No result or snippet may reveal it.
- A document is edited while a search is active. Back must restore the same query and selection.
- A save refers to a missing card after a partial or legacy restore. The story list must remain usable.
- Narrow screens and large system font settings must keep all primary actions reachable without horizontal overflow.

---

### Task 1: App Shell And Navigation

**Files:**
- Modify: `android/app/src/main/java/org/nativetavern/app/MainActivity.kt`
- Modify: `android/app/src/main/java/org/nativetavern/app/TavernModel.kt`
- Modify: `android/app/src/main/res/values/strings.xml`
- Test: `android/app/src/androidTest/java/org/nativetavern/app/NavigationTest.kt`

**Interfaces:**
- Consumes: Existing `TavernModel.page`, `TavernModel.chat`, and existing page composables.
- Produces: Stable route identifiers for 角色、故事、资料、扩展、设置 and a back-stack value that can restore the prior area and story search state.

- [ ] **Step 1: Add navigation tests** asserting five labeled destinations, a selected destination after tapping, and Android back restoring the prior destination.
- [ ] **Step 2: Run the new instrumentation tests and confirm the missing destination fails.**
- [ ] **Step 3: Implement a five-destination app shell and a small route/back-stack model without changing core behavior.**
- [ ] **Step 4: Run `:android:app:assembleDebug :android:app:assembleDebugAndroidTest :android:app:lintDebug` and the navigation tests.**
- [ ] **Step 5: Commit the shell and navigation changes.**

### Task 2: Role Library And Story Overview

**Files:**
- Modify: `android/app/src/main/java/org/nativetavern/app/Library.kt`
- Modify: `android/app/src/main/java/org/nativetavern/app/MainActivity.kt`
- Modify: `android/app/src/androidTest/java/org/nativetavern/app/StoryTest.kt`
- Test: `android/app/src/androidTest/java/org/nativetavern/app/NavigationTest.kt`

**Interfaces:**
- Consumes: Task 1 route identifiers and current `TavernModel.entries`, `TavernModel.open`, and `TavernModel.create`.
- Produces: Role cards with direct edit and story access, plus a filterable all-story overview with role, recent message, activity state, and open action.

- [ ] **Step 1: Add UI assertions for the role list, an all-story list, role filtering, and opening an existing save.**
- [ ] **Step 2: Run the assertions to identify the current missing story overview behavior.**
- [ ] **Step 3: Implement role and story list layouts using the approved reading-focused palette and existing model data.**
- [ ] **Step 4: Run the story instrumentation tests and full Android debug build and lint tasks.**
- [ ] **Step 5: Commit the role and story screens.**

### Task 3: Cross-Role Search And Return State

**Files:**
- Modify: `src/db.rs`
- Modify: `src/lib.rs`
- Modify: `android/app/src/main/java/org/nativetavern/app/TavernModel.kt`
- Modify: `android/app/src/main/java/org/nativetavern/app/MainActivity.kt`
- Test: `src/tests.rs`
- Test: `android/app/src/androidTest/java/org/nativetavern/app/StoryTest.kt`

**Interfaces:**
- Consumes: Task 1 route/back-stack model and Task 2 save and role presentation.
- Produces: Search records containing category, item identifier, optional save identifier, optional turn identifier, and a safe display snippet. Story search returns every visible matching turn.

- [ ] **Step 1: Add a Rust test with two saves, multiple matching visible turns, one hidden match, and matching library content.**
- [ ] **Step 2: Run the test and confirm current search omits library items and later turns.**
- [ ] **Step 3: Extend search output for library documents and all visible matching turns while retaining hidden-message exclusion.**
- [ ] **Step 4: Add UI tests opening a later message and a document result, then returning with the original query and filter state.**
- [ ] **Step 5: Implement grouped cross-role search and deep result navigation with preserved query and scroll position.**
- [ ] **Step 6: Run `cargo test --locked --lib`, the Android story tests, Android debug build, and lint.**
- [ ] **Step 7: Commit the search and return-state changes.**

### Task 4: Materials And Extension Management

**Files:**
- Modify: `android/app/src/main/java/org/nativetavern/app/Library.kt`
- Modify: `android/app/src/main/java/org/nativetavern/app/Studio.kt`
- Modify: `android/app/src/main/res/values/strings.xml`
- Test: `android/app/src/androidTest/java/org/nativetavern/app/NavigationTest.kt`
- Test: `android/app/src/androidTest/java/org/nativetavern/app/PanelTest.kt`

**Interfaces:**
- Consumes: Task 1 navigation, existing `Collection`, `ImportButton`, `ExportControls`, `Options`, and `ScriptPanel`.
- Produces: A materials area for personas, worldbooks, presets, and regex items, plus an extensions area for scripts, quick replies, grants, and runtime status.

- [ ] **Step 1: Add tests that locate the existing material types and open extension permission controls from their new destination.**
- [ ] **Step 2: Run them and confirm the current screen split does not satisfy the new destination contract.**
- [ ] **Step 3: Move the existing editors and permission controls into focused destination composables while preserving actions and dialogs.**
- [ ] **Step 4: Run editor, panel, navigation, build, and lint checks.**
- [ ] **Step 5: Commit material and extension screens.**

### Task 5: Workbench And Reading Polish

**Files:**
- Modify: `android/app/src/main/java/org/nativetavern/app/Studio.kt`
- Modify: `android/app/src/main/java/org/nativetavern/app/MainActivity.kt`
- Modify: `android/app/src/main/java/org/nativetavern/app/Library.kt`
- Modify: `android/app/src/main/java/org/nativetavern/app/TavernModel.kt`
- Modify: `android/app/src/androidTest/java/org/nativetavern/app/StoryTest.kt`
- Modify: `android/app/src/androidTest/java/org/nativetavern/app/VariableTest.kt`

**Interfaces:**
- Consumes: Task 1 routes, Task 2 story overview, Task 3 deep-link return state, and Task 4 extension destination.
- Produces: Responsive story reading, readable tabbed workbench areas for prompt, timeline, world and EC state, and clear extension run feedback.

- [ ] **Step 1: Add assertions for workbench destinations, return-to-message behavior, and no-overflow text bounds at compact test dimensions.**
- [ ] **Step 2: Run those assertions and record the present behavior.**
- [ ] **Step 3: Implement workbench navigation and tighten chat reading hierarchy, control grouping, loading feedback, and accessibility labels.**
- [ ] **Step 4: Run all Android instrumentation tests, debug assembly, and lint.**
- [ ] **Step 5: Review diffs for all five design areas and commit the final UI pass.**

## Final Verification

Run `cargo test --locked --lib`, `:android:app:assembleDebug`, `:android:app:assembleDebugAndroidTest`, `:android:app:lintDebug`, and `:android:app:connectedDebugAndroidTest` when an authorized Android device is available. Do not install, uninstall, clear data, produce a release package, or publish.
