# contextCompiler

## Can a coding agent do more with the context it already has?

I've been thinking about how coding agents use all the information they collect while working. They read code, run commands, see errors, make decisions, and talk with us. After a while, all of that can end up in the model's context at once.

Some of it is still important. Some of it was only useful for an earlier task. And some of it is repeated or no longer true. So the question behind contextCompiler is: can we organize that information better before it reaches the model?

contextCompiler is an exploration of that idea. It would sit between a coding agent and its language model, and help build a useful context for each task while staying within the model's token budget.

This project is still at the research and design stage. The ideas here are a proposed direction, not a claim that the system is already built or that it has been proven to improve coding agents.

## The problem

Coding agents work through long sequences of messages and actions. They collect user requests, assistant replies, tool calls, command output, code references, errors, and decisions.

As the session gets longer, the context can become a mix of useful and not-so-useful information. Old details might stay around after they stop mattering. At the same time, an important constraint from earlier in the project can get buried or forgotten.

One answer might be to give models a larger context window. But a larger window can still fill up with information that doesn't help with the current task. Smaller local models also have tighter limits to begin with.

So I'm interested in whether we can make better use of the context space that is already available, instead of only trying to make that space bigger.

## The idea

The proposed system would keep a structured view of what has happened during a coding session. When the agent needs to do something, contextCompiler would use the task to decide what should go into the next model input.

It would need to recognize different kinds of information, notice when something is repeated or outdated, and keep track of how facts relate to each other. It could condense some information when that is safe. But exact things like code, identifiers, interfaces, and user constraints need more care. A summary shouldn't quietly change what they mean.

This wouldn't just be a one-time summary of the conversation. New events could change what we know, replace an earlier fact, or make something from the past relevant again.

The goal isn't just to use fewer tokens. The goal is to remove context that isn't helping while still keeping the information needed to do the task correctly. Ideally, that means maintaining or improving task completion, coding correctness, and the agent's ability to remember important project information.

## The three context layers

The first idea uses three layers. I think of them as different responsibilities, rather than three boxes with fixed token sizes.

| Layer | What it is for | Examples |
| --- | --- | --- |
| **L1 — Immediate working context** | Things needed for the current task or next response. | The current request, relevant files and symbols, active errors, immediate plan, recent tool results. |
| **L2 — Active project context** | Project information that is likely to matter across tasks. | Architecture decisions, build and test commands, constraints, interfaces, conventions, dependency choices. |
| **L3 — Retained context** | Information that isn't needed right now, but might matter again later. | Resolved issues, older decisions, completed work, previous debugging details. |

An item could move between these layers as the task changes. For example, a past debugging note might not matter for a new feature, but become useful again if the same error returns.

Moving an item shouldn't mean deleting the original event it came from. The original record should remain available, and the compiler should be able to bring older information back when it becomes relevant.

## Things the design should care about

- **Where information came from.** A fact or summary should link back to the message, file, or tool result that supports it.
- **Keeping exact details exact.** Code, identifiers, interfaces, user constraints, and output used as evidence shouldn't be silently rewritten into an approximate summary.
- **Showing when something changed.** If a new fact replaces an old one, that relationship should be recorded. The history shouldn't quietly change underneath us.
- **Relevance to the current task.** What matters depends on what the agent is being asked to do, what that task depends on, and how much room the model has.
- **Replaceable parts.** The main compiler should be able to work without being tied to one database, tokenizer, model provider, or coding agent.
- **A simple starting point.** It makes sense to begin with rules we can inspect and understand. Model-assisted extraction or summarization can come later if experiments show that it helps.
- **Care with project data.** Model integration should be optional. Project data shouldn't be sent to an outside service by default, and an adapter should explain what it sends.

## How it could work

```text
Agent events
    │
    ▼
Ingestion ──► Append-only event log
    │
    ▼
Extraction and updates ──► Structured context store
    │                              │
    └──────────────────────────────┤
                                   ▼
Task + token budget ───────► Context compiler
                                   │
                                   ▼
                         Compiled context + manifest
                                   │
                                   ▼
                             Model adapter
                                   │
                         result / feedback events
```

### 1. Ingestion

The system needs a way to receive events from an agent: user and assistant messages, tool calls, tool results, file references, and task boundaries. Each event should have a stable ID and a timestamp. It should also keep useful details like where the event came from, which session it belongs to, and what kind of event it is.

Raw content could be kept depending on the storage settings. The main thing is that later information can point back to the event it came from.

### 2. Finding and updating information

Events could be used to make context items such as project rules, decisions, facts, code references, errors, or current task state.

Each item should say where it came from, how it was found, whether it needs to stay exact, what other information it depends on, and which layer it is in. If two facts disagree, or a newer one replaces an older one, that should be recorded too.

At first, this could use simple rules and let a caller add structured items directly. An extraction model could be optional later. That way, the first version doesn't need to rely on an LLM just to manage context.

### 3. Storage

The original event history should be append-only. Extracted context can live separately, because it may be updated or reorganized as the project changes.

SQLite seems like a reasonable first persistent store for a single-user prototype. It is local, easy to inspect, and doesn't need a separate server. The compiler should talk to a storage interface, so an in-memory store can be used first and another database could be tried later.

If persistent storage is added, the project will also need to think about schema changes, transactions, backups, and how long information should be kept.

### 4. Compiling context

When given a task and a token budget, the compiler would choose relevant items, account for known replacements, include information those items depend on, and arrange the result for the model.

Exact information should either be included as it was recorded or left out with a clear reason. It shouldn't be shortened without saying so. If a summary is included, it should still point to its source.

The result should include the prompt-ready context and a manifest. The manifest would show what was included, left out, or summarized, and why. This should make it easier to understand what the compiler gave the model when something goes wrong.

### 5. Model and agent integration

The main library shouldn't require one particular model provider. It could define small interfaces for token counting and optional model-based extraction or condensation.

An agent adapter would turn the agent's events into the format contextCompiler understands, then pass the compiled context to the model. Tokenizers and prompt formats differ across models, so those details should live in adapters rather than in the main compiler.

## Implementation plan

I'm thinking of writing the context manager in Rust and then trying it with a small local model. That seems like a useful first experiment because local models make the context limit a real constraint, and it lets us see whether compiled context actually helps with coding tasks.

The order matters here. First we need a compiler whose choices we can understand. Then we can connect it to a local model and compare normal history with compiled context. The model should help us test the idea, but the first compiler shouldn't depend on another model to decide what information to keep.

### Phase 1: Build the Rust core

Start with a Rust library and an in-memory store. Define serializable types for `Event`, `ContextItem`, `SourceRef`, `Layer`, `Exactness`, `TaskQuery`, `TokenBudget`, and `CompilationResult`.

Events should be append-only, and each derived context item should link to its source event. Add a few deterministic ways to create items, plus an API for inserting structured items directly. Make layer changes explicit and record why an item moved.

The compiler can start with straightforward rules: match the task against item text and file or symbol names, include required dependencies, prioritize items, protect exact content, and check the token budget. It should return a manifest showing what it selected, what it left out, and why.

### Phase 2: Try it with a small local model

Pick one small local model that can handle a simple coding task and run it with a fixed setup. The first test doesn't need a full coding-agent integration. Give it a small repository, a task, and a set of events, then compare two inputs:

1. A baseline made from recent conversation history.
2. Context compiled by the Rust library for the same task and budget.

Use a few tasks that need different kinds of information: a current error, a project instruction from earlier in the session, an exact code detail, and an older decision that only becomes relevant later. Keep the model and task the same for both inputs so the comparison means something.

For an early experiment, a rough token estimate may be enough to explore the flow. But it shouldn't be treated as the model's actual token count. Once we know the model and its prompt format, use its tokenizer or runtime token counting if available. Leave room for system prompts and formatting overhead too.

### Phase 3: Measure what changed

Check whether the model completes each task correctly, whether it misses information that was available, how many tokens each input uses, and how long compilation takes. Also look for cases where a summary changes a fact or the compiler leaves out something the model needed.

The first results might show that simple rules are enough for some information and not enough for other information. That's useful. It gives us a reason to improve a specific part instead of adding complexity everywhere.

### Phase 4: Add persistence and improve the compiler

After the basic experiment works, add SQLite behind the same storage interface so events and context can survive across runs. Include schema migrations and a way to inspect or export stored records.

Then improve selection and extraction based on the results. Only after the deterministic version gives us a baseline should we try optional model-assisted extraction or condensation. If those are added, keep them behind interfaces so the Rust core can still run without a model service.

This is an initial plan, not a fixed roadmap. If the local-model experiment shows the compiler isn't helping, the next step should be to understand why before making it bigger.

The current experiment uses a local server that exposes an OpenAI-compatible chat-completions API. For example, if a local model runtime is listening on port `1234`, the fixture can be run with:

```text
cargo run --features local-http --bin context-experiment -- examples/experiment_cases.json http://127.0.0.1:1234 local-model 1200 1
```

The command takes a case file, endpoint, model name, context budget, and optionally the number of recent events for the baseline. It prints a JSON report with both outputs, token estimates, elapsed times, and simple expected-phrase checks. Those phrase checks are only a smoke-test measure; real coding evaluation should use task-specific acceptance criteria.

SQLite support is optional for the library and enabled with the `sqlite` feature. The OpenCode JSON adapter requires it so it can retain project context between sessions.

### OpenCode plugin

There is now a first OpenCode adapter in `.opencode/plugins/context-compiler.js`, written for the OpenCode `1.18.x` plugin API installed on the development machine. It uses `experimental.chat.messages.transform`, which runs before messages are sent to the model. The hook calls the Rust compiler and keeps the selected messages for that request. It changes the outgoing request only; it does not rewrite the saved session transcript.

To try it from this repository:

1. Build the JSON adapter and SQLite support with `cargo build --features sqlite --bin context-compiler`.
2. Start OpenCode with this repository as the project. It should discover the local JavaScript plugin under `.opencode/plugins`.
3. Optionally point the plugin at the built executable. In PowerShell, use `$env:CONTEXT_COMPILER_BIN = (Resolve-Path .\target\debug\context-compiler.exe).Path` before starting OpenCode. Without this setting, the plugin runs `cargo run --features sqlite --bin context-compiler` for each model request.
4. Optionally set `CONTEXT_COMPILER_TOKEN_BUDGET` to change the approximate context budget. It defaults to `8192`.

The compiler stores session events and context items in a project-local SQLite database at `.context-compiler/context.sqlite3`. It also extracts candidate facts from user statements that begin with explicit markers such as `project decision:`, `always`, `must`, `avoid`, or `use`. Extracted statements keep their source event ID and are available to later sessions in the same project. This is a rule-based first pass; it can miss facts or treat a directive as a lasting project rule.

For each request, the compiler selects relevant older messages and stored facts using simple lexical overlap and layer priority. The plugin can combine those selected items into one earlier context message, while keeping the current user message and tool/non-text messages intact. This is extractive condensation: it reuses selected source text instead of inventing a semantic summary. Tool output is preserved for tool-call continuity, so long tool results can still take up a lot of context.

The plugin currently handles the regular agent message path. It does not transform OpenCode's separate compaction requests.

## In simple words

contextCompiler is a helper that looks at the conversation before OpenCode sends it to the model. It tries to keep the older parts that seem useful for the current task and squeeze them into one earlier context message. OpenCode still controls the coding tools, and the model still does the coding.

### What happens during a request

1. You send a message in OpenCode.
2. Before OpenCode sends the conversation to the model, the plugin passes the messages to the Rust compiler.
3. The compiler saves new messages and their source IDs in a SQLite file inside the project. It also looks for clear user statements that might be lasting project facts, like `Project decision: use Rust`, `always`, or `avoid`. The original statement stays in the event history so the extracted fact can be traced back to it.
4. The compiler compares the current request with earlier messages and saved facts. It uses simple word matching and priorities to choose what looks relevant.
5. The plugin puts selected older text into one context message, keeps your latest message, and keeps tool and non-text messages that OpenCode may need to continue tool use.
6. OpenCode sends that request to the model. If the model asks to read or edit a file or run a command, OpenCode runs the tool and gives the result to the model. The plugin runs again before the next model request.

The plugin changes only the request being sent to the model. It does not delete the original OpenCode conversation. On a later session in the same project, the compiler can read saved messages and extracted facts from the project SQLite file.

### What it does and what it does not do yet

Right now, the compiler does not write a new meaning-based summary. It gathers selected original text into a shorter context block. Its fact extraction is a small set of rules, so it can miss a useful fact or mistake a one-time instruction for a lasting preference. Its token count is an estimate based on characters, not the exact tokenizer for your model.

Tool and non-text messages stay in the request for safety, so a very large tool result can still make the prompt large. The project database stores text and derived facts locally; it is not sent to another model by the compiler. OpenCode sends the final request to whichever model you configured there.

### Possible module layout

```text
src/
  lib.rs
  event.rs          # events and source references
  item.rs           # context items, layers, exactness, dependencies
  store.rs          # storage interfaces and in-memory implementation
  compile.rs        # selection, ordering, budget checks, manifest
  token.rs          # token counter interface and simple estimator
  sqlite.rs         # optional persistent backend
  bin/
    context_compiler.rs  # JSON adapter used by OpenCode
```

This is only a starting point for organizing the code. The main data model and compiler should stay independent from SQLite and model SDKs. The local model connection can be a small experiment program or adapter outside the core library. It also makes sense to keep dependencies limited until there's a clear reason to add one.

For the first version, I don't think embeddings, a vector database, or an external LLM service should be added just because they are common options. They can be considered if experiments show that the simpler approach is not enough.

### Things the first version shouldn't assume

- A summary is always safer or cheaper than the original information.
- Newer information is always more relevant.
- One similarity score is enough to decide whether something can be left out.
- Every model counts tokens or formats prompts in the same way.
- An extraction model can always tell whether something is current or historical without source links and update rules.

## How to evaluate the idea

The useful comparison would be an agent using its regular conversation history against the same agent using compiled context. Keep the model, repository, tasks, tools, and token budget the same where possible.

The tasks should test different kinds of memory. Some should depend on an earlier project constraint, some on exact code details, some on recent debugging, and some on an older decision that needs to be found again.

Things to measure could include:

- Whether the task was completed correctly, using acceptance criteria for each task.
- Whether useful information was kept and required information was missed.
- How many prompt tokens were used, measured with the target model's tokenizer when possible.
- How long compilation takes and what extra model or storage work it requires.
- Whether extraction or summarization adds unsupported or outdated facts.
- Whether the compiled result can be reproduced, and whether its manifest helps explain failures.

We should report failures as well as improvements. Saving tokens by itself doesn't prove the system is better. A simple recent-history cutoff could also be tested as a baseline, alongside the original history, to see if the more involved approach is actually helping.

## Questions I still have

- How does the usefulness of a piece of information change with the task?
- Which facts need to stay exact, and how do we enforce that?
- How should dependencies and disagreements between facts affect what gets selected?
- When should information move between L1, L2, and L3?
- Which updates can happen incrementally without reprocessing the whole session?
- How much extra time and computation is acceptable for different models and tasks?
- Can a transparent, deterministic version help enough before adding model-assisted extraction?

## Current status

contextCompiler is still a research prototype, but it now has a Rust compiler, optional SQLite storage, and an OpenCode plugin for the installed OpenCode 1.18.x API. The plugin keeps a project-local event and context store, extracts a narrow set of candidate facts from user statements, selects relevant context with deterministic lexical matching, and condenses selected older text into an extractive context message.

The next work is to evaluate it against an unmodified OpenCode session, improve the extraction and selection rules based on failures, and handle large tool outputs without breaking tool-call continuity. It hasn't yet been shown to improve coding task success.

## Contributing

At this stage, useful contributions could help make the idea easier to test: clarifying terms, finding related research, suggesting measurable tasks, or improving the architecture and its failure analysis.

Implementation proposals should explain what behavior they add and how we could tell whether it helps.

## License

No license has been selected yet. Until one is added, reuse and redistribution permissions are not granted by this repository.
