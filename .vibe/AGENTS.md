# sg_to_gd Project Configuration

## Test Automation

### Post-Implementation Hook
After any code changes in the `src/` directory, the following commands MUST be run:

```bash
# Run all tests
cargo test

# Check for linting issues
cargo clippy

# Verify formatting
cargo fmt --check
```

### Test Commands Reference
| Command | Purpose |
|---------|---------|
| `cargo test` | Run all tests |
| `cargo test -- --nocapture` | Run tests with output |
| `cargo test utils_tests` | Run specific module |
| `cargo test test_name` | Run specific test |
| `cargo test --lib` | Run unit tests only |
| `cargo test --test cli_tests` | Run specific integration test file |

### Quality Gates
- [ ] All tests must pass before pushing to any branch
- [ ] All tests must pass before merging to main
- [ ] New features require new tests
- [ ] Bug fixes require regression tests
- [ ] Code coverage should not decrease

### Vibe Agent Instructions
When implementing features for this project:
1. Always check if there are existing tests that need updating
2. Add new tests for all new functionality
3. Run `cargo test` after implementation to verify
4. Fix any failing tests before considering implementation complete
5. Document new test files in this configuration

### Pre-Commit Checklist
- [ ] `cargo test` passes
- [ ] `cargo clippy` passes (no warnings)
- [ ] `cargo fmt --check` passes
- [ ] All tests pass
