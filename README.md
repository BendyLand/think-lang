# *Think* Language

## Background/Idea

This project was born out of the desire to have a very simple way to express logical ideas in a programming language.

I don't necessarily dislike the existing logic programming languages, such as Prolog and CLIPS, but I found myself getting more frustrated using them than I wanted to be. There were times when I just wanted a nice, easy way to quickly check a logical problem I had. Every single one of those times, I always found my way back to Python or Ruby and just wrote some imperative code to handle it. This is a fine workaround for most people and situations, and for the ones it isn't fine for, Prolog usually does the trick; but I wasn't satisfied with that.

So what's the remaining solution? To create my own, of course!

## About

*Think* is a general-purpose logic programming language with a focus on simplicity, built by someone who has always had a certain affinity for understanding and expressing logical concepts in the real world. Unlike my other language development project, *[Prog](https://github.com/BendyLand/prog-lang)*, this is **not** a project made for the purpose of learning. Instead, I am viewing it as more of a chance for me to implement a tool that I don't see available in the current software landscape (which will happen to help me learn as I work on it... big difference).

## Name

I am calling this project *Think*. In my eyes, a general-purpose logic programming language should be able to offload some of the brainpower in decision-making from you onto your machine. Of course, they have their more "academic" uses, but my primary objective is to make a language that anyone can learn in less than a day, which will help them reason about, and *think* through their problems.

## Design

My goal is for this language to have a minimalist syntax which resembles a blend of high-level languages, like Python and Ruby, with a set of declarative terms which more closely resemble something like a SQL or LINQ query.

My other goal is for the language to be executable in the same way as an interpreted, general-purpose programming language. One of my biggest frustrations with Prolog is the need to either interact with your rules through REPL queries or by writing a main entry point and loading it into the shell. I was always looking for a nice, simple, script-looking file that I could run like an executable, so that is the design that *Think* uses.

## Types

As a logic language, the primary mechanism by which evaluation occurs is symbolic reasoning. This means that there are **no primitive data types in this language**.

Instead, the basic (and only) type that comprises the data itself is made up of plain symbolic text (`person`, `upper-manager`, `"Senior VP"`, etc.)—called the **"data"** type.

In addition to the `data` type, `Think` includes collection types (ordered `[ ... ]` groups, unordered `{ ... }` sets, set algebra `|` / `&` / `\`, and `+` compositions), hypothetical scenario blocks (`given`, `without`, `contradicts`), relational synthesis (`solve`), and declarative query keywords (`?`, `find ... in ... where ...`, `explain`, `assert`, `possible`) that allow logical expressions to be evaluated directly inside executable `.th` scripts.

---

## Language Guide

### 1. Data, Facts (`<-`), Imports (`use`), and Composition (`+`, `distinct`)

```think
use "shared_domain.th"            # Import declarations, facts, and rules from another .th file

person                            # Create raw symbolic data
parent <- person                  # Assign `person` data to `parent`
child  <- person                  # Assign `person` data to `child`
child = parent + distinct parent  # Rule: a `child` is composed of two distinct parents

{ alice, bob } <- parent          # Assign `parent` to an unordered group
emma <- alice + bob               # Compose `emma` from `alice` and `bob`

? emma == child                   # => true (inferred automatically!)
? emma == person                  # => true (inherited transitively via `child <- person`)
possible child                    # Lists valid combinations (`alice + bob`)
```

### 2. Collections, Implicit Ordering (`[ ... ]`, `{ ... }`) & Set Algebra (`|`, `&`, `\`)

Placing items in square brackets `[ ... ]` defines an implicit ascending order (`<`, `>`, `<=`, `>=`) that specialized variables inherit automatically, while named sets can be combined using union (`|`), intersection (`&`), and difference (`\`):

```think
employer
employee

[ associate     <- employee,
  manager       <- employee,
  upper-manager <- employee,
  company       <- employer ]     # associate < manager < upper-manager < company

staff = { alice, bob, carol, dana, acme }
leadership = manager or upper-manager

individual_contributors = (staff & employee) \ leadership
decision_makers         = (staff & leadership) | { acme }
```

### 3. Rules, Constraints (`=`), Action Relations (`->`) & Relational Traits

- **Constraints** on existing data/variables enforce logical invariants (contradictions are caught automatically):
  ```think
  employee = not employer
  company  = not employee
  ```
- **Derived concepts** on new names classify matching entities:
  ```think
  leadership = manager or upper-manager
  ```
- **Action facts, recursive rules & algebraic traits (`symmetric`, `transitive`)** relate entities using `->` with cycle-safe fixpoint evaluation:
  ```think
  manages: A -> B = (A == upper-manager and B == employee and B < A) or (A == manager and B == associate)
  pays: A -> B = A == company and B == employee
  can_promote: A -> B = A > B and B != upper-manager

  # Algebraic traits automatically close binary relations without recursive boilerplate
  symmetric borders
  transitive reachable
  borders: france -> belgium
  reachable: A -> B = borders(A, B)
  ```

### 4. Queries, Quantifiers, Proof Explanations & Assertions

Write queries directly inside any `.th` file and run it like a Python or Ruby script:

```think
# Yes/no truth checks (or include an uppercase variable like `Who` to solve for bindings!)
? pays: company -> associate
? can_promote: manager -> Who

# SQL / LINQ-style declarative search (with early-pruning constraint solving)
find Boss, Report in staff where manages: Boss -> Report

# Capture query results into a set variable for downstream reasoning
promotable = find X in staff where can_promote: manager -> X

# Step-by-step proof tree showing *why* an expression is true or false (with witnesses)
explain can_promote: manager -> associate

# Self-checking script assertions (exits non-zero with a proof trace on failure)
assert all X in promotable: X == associate
assert one Org in staff: Org == company
assert no X in individual_contributors: manages(X, bob)
```

Supported logical operators and predicates inside expressions:
- Connectives: `and`, `or`, `not`, `xor`, `=>` (logical implication)
- Comparisons: `==` (or `is`), `!=` (or `is not`), `in`, `not in`, `<`, `>`, `<=`, `>=`
- Uniqueness: `distinct(A, B, C)`
- Quantifiers: `all X in group: <expr>`, `any X in group: <expr>`, `no X in group: <expr>` (or `none`), `one X in group: <expr>` (exact uniqueness)
- Contradiction check: `contradicts { <statements> }`

### 5. Hypothetical Scenarios (`given`, `without`, `contradicts`)

Simulate counterfactual changes in an isolated fork of the Knowledge Base without mutating global state:

```think
given {
    without alice <- associate
    alice <- manager

    ? alice == leadership
    find Report in staff where manages: alice -> Report
}

# Check or search over hypothetical contradictions directly inside expressions
? contradicts { alice <- employer }
valid_employers = find X in staff where not contradicts { X <- employer }
```

### 6. Relational Constraint Synthesis (`solve`)

Beyond solving fixed query variables with `find`, `solve` synthesizes an entire relation `action: domain -> [distinct] codomain` satisfying arbitrary quantified and global constraints (ideal for scheduling, map/graph coloring, and assignment problems):

```think
solve colored: country -> palette where
    all A in country: all B in country:
        borders(A, B) => no C in palette: (colored(A, C) and colored(B, C))

# Use `distinct` on the target domain for 1-to-1 (injective) assignments
solve on_call: shift -> distinct engineer where
    any E in engineer: on_call(thu, E) and E >= senior
```

---

## Building, Running & Exporting

*Think* is implemented in pure, zero-dependency Swift.

```bash
# Build optimized binary
swift build -c release

# Run scripts
./.build/release/think think-files/test.th
./.build/release/think examples/01_family_tree.th
./.build/release/think examples/02_company_hierarchy.th
./.build/release/think examples/03_logic_puzzle.th
./.build/release/think examples/04_access_control.th
./.build/release/think examples/05_what_if_scenarios.th
./.build/release/think examples/06_graph_coloring_and_scheduling.th

# Structured JSON output (for scripting interop) & ontology graph export
./.build/release/think --json examples/03_logic_puzzle.th
./.build/release/think --graph examples/02_company_hierarchy.th   # Mermaid flowchart
./.build/release/think --dot examples/02_company_hierarchy.th     # Graphviz DOT

# Launch the interactive REPL (supports :kb, :json, :graph, :dot, :load, :reset)
./.build/release/think -i think-files/test.th

# Run test suite
swift test
```

## Editor Support (Helix / Tree-sitter + Built-in LSP)

*Think* includes both a Tree-sitter grammar (`editor/tree-sitter-think/`) and a built-in zero-dependency Language Server (`think --lsp`) providing live syntax & contradiction diagnostics, hover Knowledge Base inspection, go-to-definition, document symbols, and completions:

```bash
./editor/install-helix.sh
```
