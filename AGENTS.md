# AGENTS.md

Guidance for AI agents working in this repository.

This repository implements a simulation and analysis workflow using hoomd-rs to perform
the simulations and row to drive the workflow. It started as a template Rust crate
that implements Monte Carlo simulations with the Lennard-Jones interaction model.
To accomplish their research goals, users of the template will change the model
and state points and add actions. Users may implement any of these steps in other
languages, such as Python.

## Environment

Rust dependencies are managed with cargo (`Cargo.toml` / `Cargo.lock`). The hoomd-rs
reference documentation is provided by `.opencode/opencode.json`. The "branch" key
sets the version to use as a reference.

Non-Rust dependencies may be managed externally or with pixi (`pixi.toml`).

## Code organization

- `src/benchmark.rs`: Measure the performance of a simulation model.
- `src/model.rs`: Defines the simulation model; what goes in the model state,
  initialization, and how to advance it.
- `src/simulate.rs`: Drives the model step by step. Handles logging, trajectory storage,
  user feedback, wall time management and serialization/deserialization.
- `src/state_point.rs`: Parameters that drive the model.
- `src/bin/action.rs`: Command line driver that executes actions on workspace directories.
- `src/bin/populate_workspace.rs`: Creates workspace directories for all state points
  of interest.

## Changing the model

The template repository implements a sample `LennardJonesModel` and associated
`StatePoint`. Replace these placeholders when implementing a new model. If the current
model is not `LennardJonesModel`, be certain of the user's intent before you make
changes to the current model or implement a new one alongside it.

It is possible to implement multiple models. Each needs its own struct, state point,
and actions. They share a single workspace. Use row's `action.group.include` feature
to apply the different models to distinct subsets of the workspace.

When implementing a model, use existing hoomd-rs API whenever possible.

When the user asks for a model or simulation method that is not in hoomd-rs:
- First, evaluate the complexity of the implementation.
  - Trivial: Custom structs with derive macros or short impl blocks. Simple
    modifications to the simulation loop.
  - Moderate: Custom structs or simulation loop modifications with moderate length but
    otherwise straightforward implementations.
  - Extreme: Methods that require complex data structures or difficult/lengthy
    implementations.
- Ask the user before implementing a model with extremely complex custom code.
  Use your best judgment for moderate complexity work.

## Adding an action

To implement an action in Rust:
- Implement the action's function in a new module: `src/<action name>.rs`.
  - Computationally expensive actions should take a single `directory: &Path` argument.
  - Inexpensive actions can operate in serial on a list of directories
    `directories: Vec<PathBuf>`.
  - Do not execute actions in parallel (more testing with the Rust MPI library is needed
    before attempting this).
- Declare the module in `src/lib.rs` (`mod <action name>;`) and export the action's
  function with `pub use`, as done for `benchmark` and `simulate`.
- Add a new subcommand for the action to the `Commands` enum in `src/bin/action.rs`
  and handle it in the `match`.

Add every new action, in any language, to `workflow.toml`:
- Set `group.maximum_size` to 1 if the action can only process one directory at a
  time, otherwise set it to a batch size that is likely to complete in less than 24
  hours.
- Set `resources.threads_per_process` based on the action's implementation. Most
  hoomd-rs API calls use only 1 thread. Set `threads_per_process` greater
  than 1 only when the used API calls will actually execute in parallel
  (check their documentation). Parallel operations in hoomd-rs typically scale
  well to 4 threads, sometimes up to 8. Benchmark the scaling performance to choose an
  appropriate value.
- Set the wall time (`resources.walltime.per_directory`) to the expected run
  time of the action plus at least a 20% buffer, but usually not more than 24
  hours for the whole batch (`walltime.per_directory * group.maximum_size`).
  Some clusters allow longer jobs, while others have shorter limits. When the
  wall time limit is reached, long-running simulation jobs will save a restart
  file and return to the eligible status.

## The workspace

The `workspace` directory holds the simulation output. It is listed in `.gitignore`.
Subdirectories in `workspace` are named with the hash of the state point by
hoomd-workspace (Rust) or signac (Python).

## Build

```bash
cargo build --release --quiet
```

- Build in release mode by default. `workflow.toml` calls `target/release/<binary>`
  directly.

## Unit tests

```bash
cargo test --quiet
```

- The template contained no unit tests. Users might add tests in their code.

## Documentation

```bash
cargo doc --no-deps --quiet
```

- Rustdoc generates human-readable HTML output from the documentation comments.
- The user-facing explanations are in `hoomd-rs/doc/src/workflow-tutorial`.

## Format

```bash
cargo fmt   # Format Rust code files
```

## The workflow

`workflow.toml` defines the simulation workflow. Users will invoke `row` to execute
the workflow's actions on directories in `workspace`. `row` submits SLURM jobs to HPC
clusters. A typical simulation workflow consists of initialize, equilibrate, sample,
and analysis steps (some steps may be merged).

```bash
row show status --no-progress # Summarize the current status of all actions.
row show directories --no-progress --action <action name> --<status> --short # List the directories with a given status.
row clean # Clear the row cache.
```

- Ask the user before running `row submit`, because it submits real SLURM jobs to the
  cluster.
- Row caches each directory's status. Clear the cache any time you delete output files
  to make the directory eligible again.

## Workflow tests

- First, identify an eligible directory: `row show directories --no-progress --action <action> --eligible --short`
- Execute the action binary or script directly to test it for a short time. Set
  the wall time to the 5 minute buffer (`WALL_TIME_BUFFER` in `src/simulate.rs`) plus
  the desired run time. This example runs for about 2 minutes:
  ```bash
  ACTION_WALLTIME_IN_MINUTES=7 target/release/action -vv <action> <directory>
  ```
  Omit the leading `workspace/` to run in `workspace/<directory>`.
- Executing an action will modify files in `workspace/<directory>`. This is OK.
  Only save/restore state when explicitly requested by the user.
- When you run an action by hand rather than through row submit, run `row scan`
  afterwards so row updates the directory status.

## Benchmark

```bash
target/release/action benchmark <directory>
```

- The benchmark action runs for a short time and reports simulation performance.
- It does not write any output to the directory.
- For Monte Carlo simulations, compare trial moves/s when changing state point
  parameters, the number of threads, etc. The number of steps/s is still useful
  when estimating wall times.
- Benchmarks are most accurate when run on completed directories, but that is not
  always possible. When run on a newly initialized directory, the benchmark will start
  at the initial condition. Depending on the model, performance may change significantly
  as the system relaxes.
