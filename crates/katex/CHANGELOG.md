# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.4.1](https://github.com/katex-rs/katex-rs/compare/katex-rs-v0.4.0...katex-rs-v0.4.1) - 2026-12-12

### Other

- Expose nested text macro expansion locations on parse errors
- Propagate string macro lexing errors and roll back partial tokens
- Recommend cargo add instead of pinning the README to 0.2

## [0.4.0](https://github.com/katex-rs/katex-rs/compare/katex-rs-v0.3.0...katex-rs-v0.4.0) - 2026-12-01

### Other

- Upgrade the WebAssembly bindings and test runtime together
- Upgrade Rust rendering, code generation and test dependencies
- Migrate the screenshot corpus and benchmarks to maintained YAML Serde
- Format renderer and fixture tests with the CI nightly rustfmt
- Move the final vlist strut style instead of cloning its template
- Store numeric accent and kern styles without intermediate strings
- Borrow the accent and brace AST when building stretchy SVGs
- Build MathML array rows directly in final cell order
- Read relative-unit font sizes without cloning render options
- Cover ligature ranges and size parser lookahead
- Borrow parser lookahead until the token is consumed
- Move parsed arguments into accent nodes
- Parse dimension slices and move kern measurements into their nodes
- Match text ligatures without cloning the surrounding parse nodes
- Build MathML singleton groups and script children without extra buffers
- Build unbreakable HTML runs directly and allocate glue edits on demand
- Refresh DOM snapshots for borrowed math class lists
- Reuse explicit font metrics and defer fallback classes
- Lex unparameterized string macro bodies onto the expansion stack
- Reserve space for the output envelope before serializing markup
- Store short em dimensions inline in HTML styles
- Borrow recurring math and sizing class names during layout
- Keep strict warning I/O out of renderer benchmarks
- Bridge strict callback diagnostics and exceptions for WebAssembly
- Avoid temporary glyph strings and empty style allocations
- Scan macro arguments in place and fast-path literal tokens
- Report strict kerning diagnostics only for invalid unit usage
- Move fraction arguments into the AST instead of cloning each level
- Reuse vlist storage and borrow SVG paths when rendering
- Move completed MathML subtrees instead of cloning them
- Regenerate behavior fixtures against KaTeX v0.19.1
- Port reflected boxes, mapsfrom, raw percentages and final align rows
- Apply the strict policy to missing glyph metrics during rendering
- Track the KaTeX v0.19.1 release
- Clarify output guarantees and targeted benchmarks in existing guides
- Compare native output against the pinned KaTeX render corpus
- Benchmark argument scanning separately from parsing and layout
- Scale phase enclosures in the current style
- Size overlap boxes in the enclosing math style
- Preserve operator bodies and neutral script wrappers
- Align stretchy arrows, accents and their labels with KaTeX
- Match KaTeX sizing for delimiters and radicals
- Capture debug macro output in an isolated test process
- Preserve math style across explicit size changes
- Batch math spacing insertions and preserve glue across links
- Reuse stacked tokens when scanning and substituting macro arguments
- Parse verbatim delimiters at Unicode character boundaries
- Emit HTML and MathML attributes in stable order ([#46](https://github.com/katex-rs/katex-rs/pull/46))
- Return a structured error when nesting exceeds supported depth ([#45](https://github.com/katex-rs/katex-rs/pull/45))
- Merge PR #42: fix radical padding for unbraced square roots
- Fix radical padding for unbraced square roots
- Update gungraun requirement from 0.19.4 to 0.20.0 ([#38](https://github.com/katex-rs/katex-rs/pull/38))
- Optimize memory layout

## [0.3.0](https://github.com/katex-rs/katex-rs/compare/katex-rs-v0.2.4...katex-rs-v0.3.0) - 2026-09-05

### Other

- Update KaTeX Dependencies
- Add MathML CI Tests
- Update Dependencies
- Fix Issue #31

## [0.2.4](https://github.com/katex-rs/katex-rs/compare/katex-rs-v0.2.3...katex-rs-v0.2.4) - 2026-03-06

### Other

- Update strum_macros requirement from 0.27.2 to 0.28.0 ([#20](https://github.com/katex-rs/katex-rs/pull/20))

## [0.2.3](https://github.com/katex-rs/katex-rs/compare/katex-rs-v0.2.2...katex-rs-v0.2.3) - 2025-12-01

### Added

- migrate upstream KaTeX changes for hex alpha colors and macro

### Other

- Update criterion requirement from 0.7 to 0.8 ([#19](https://github.com/katex-rs/katex-rs/pull/19))
- use TokenText for parse node text fields
- Use make_text for MathML operator symbols and update MathML snapshots. ([#16](https://github.com/katex-rs/katex-rs/pull/16))

## [0.2.2](https://github.com/katex-rs/katex-rs/compare/katex-rs-v0.2.1...katex-rs-v0.2.2) - 2025-10-30

### Other

- improve code quality

## [0.2.1](https://github.com/katex-rs/katex-rs/compare/katex-rs-v0.2.0...katex-rs-v0.2.1) - 2025-10-02

### Other

- Update katex-rs version to 0.2 in README.md

## [0.2.0](https://github.com/katex-rs/katex-rs/compare/katex-rs-v0.1.1...katex-rs-v0.2.0) - 2025-10-02

### Other

- Better screenshotter
- Add gungraun based flamegraph profiling
- Add more spec tests
- Add insta snapshot tests
- Simplify the build script
- Unified clippy configuration for all crates
- Update docs
- Fix Clippy Issues
- Refactor data extraction scripts to Rust
- Update GitHub CI workflow for the latest features and configure release-plz
- Split wasm binding to a seperated crate
- Better token processing
- Use Arc in function and env map
- Reduce clone in build_html
- Simplify CssStyle for most cases
- Avoid vec flatten with push_combine_chars and optimize the parser by removing unnecessary clones
- Use ClassList to avoid clones in class list manipulations
- Make various optimizations
- Add flamegraph xtask tool
- Fix svg_geometry
- Refactor the project to use cargo  workspace
- Apply gzip filter to data json and remove lfs
- Redering fixes and improvements to reduce clone
- Fix docs and glue code
- Bump version to 0.1.1
- Initial upload
