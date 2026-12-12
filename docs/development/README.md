# Development documentation

Start at the [documentation hub](../README.md). The
[development table of contents](../../DEVELOPMENT.md) retains the original
entry point and heading links.

| Topic | Page |
|---|---|
| Specifications and acceptance references | [Development references](references.md) |
| Crates and compiler entry points | [Architecture](architecture.md) |
| Measured status and its sources | [Current status](../STATUS.md) |
| Per-rule contributions beside each live profile's total (generated) | [Contributions](contributions.md) |
| Numbered constraints and operational policy | [Rule router](../agents/README.md) |
| One checked account per C call boundary (design, no rule) | [Call-boundary relation](call-boundary-relation.md) |
| Historical cycle evidence | [Cycle status and recorded evidence](cycle-status.md) |
| Build, Lean and Windows setup | [Build and test](build-and-test.md) |
| `size_t`, `long` and enum spellings that pass Windows (LLP64) CI | [Windows types](windows-types.md) |
| Per-group audit checkpoints (`.qo`): format, resume, composition | [Audit checkpoints](audit-checkpoints.md) |
| Loading, composing and distributing provider crates | [Provider architecture and migration](../reports/provider-architecture/README.md) |
| Writing an external `quirin-audit NAME` subcommand plugin | [Audit subcommand plugins](audit-subcommand-plugins.md) |
| Current record location and every historical group | [Increment history index](increments/README.md) |

Current agent rules are routed by [AGENTS.md](../../AGENTS.md), and headline
measurements live in [STATUS.md](../STATUS.md). Read historical pages for the checkpoint they
record, and read a card's report for that card's evidence and boundaries.
