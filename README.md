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

In addition to the `data` type, `Think` includes collection types (ordered `[ ... ]` groups, unordered `{ ... }` sets, and `+` compositions) and declarative query keywords (`?`, `find ... in ... where ...`, `explain`, `assert`, `possible`) that allow logical expressions to be evaluated directly inside executable `.th` scripts.

---

## Language Guide

### 1. Data, Facts (`<-`), and Composition (`+`, `distinct`)

```think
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

### 2. Collections & Implicit Ordering (`[ ... ]`, `{ ... }`)

Placing items in square brackets `[ ... ]` defines an implicit ascending order (`<`, `>`, `<=`, `>=`) that specialized variables inherit automatically:

```think
employer
employee

[ associate     <- employee,
  manager       <- employee,
  upper-manager <- employee,
  company       <- employer ]     # associate < manager < upper-manager < company

# Shorthand ordered & unordered forms are also supported:
#   [ bronze, silver, gold ] <- tier
#   { alice, bob } <- associate
#   staff = { alice, bob, carol }
```

### 3. Rules, Constraints (`=`), and Action Parameters (`: A -> B`)

- **Constraints** on existing data/variables enforce logical invariants (contradictions are caught automatically):
  ```think
  employee = not employer
  company  = not employee
  ```
- **Derived concepts** on new names classify matching entities:
  ```think
  leadership = manager or upper-manager
  ```
- **Action facts & rules** relate one or more entities using `->` (and support recursion with cycle-safe fixpoint evaluation—even left-recursive rules never infinite-loop):
  ```think
  manages: A -> B = (A == upper-manager and B == employee and B < A) or (A == manager and B == associate)
  pays: A -> B = A == company and B == employee
  can_promote: A -> B = A > B and B != upper-manager

  # Ground relational facts & recursive rules
  parent_of: alice -> emma
  parent_of: emma -> henry
  ancestor: A -> B = parent_of(A, B) or (parent_of(A, Z) and ancestor(Z, B))
  ```

### 4. Queries, Proof Explanations & Assertions

Write queries directly inside any `.th` file and run it like a Python or Ruby script:

```think
# Yes/no truth checks (or include an uppercase variable like `Who` to solve for bindings!)
? pays: company -> associate
? can_promote: manager -> Who

# SQL / LINQ-style declarative search (with early-pruning constraint solving)
find Boss, Report in staff where manages: Boss -> Report

# Capture query results into a set variable for downstream reasoning
promotable = find X in staff where can_promote: manager -> X

# Step-by-step proof tree showing *why* an expression is true or false
explain can_promote: manager -> associate

# Self-checking script assertions (exits non-zero with a proof trace on failure)
assert all X in promotable: X == associate
```

Supported logical operators and predicates inside expressions:
- Connectives: `and`, `or`, `not`, `xor`, `=>` (logical implication)
- Comparisons: `==` (or `is`), `!=` (or `is not`), `in`, `not in`, `<`, `>`, `<=`, `>=`
- Uniqueness: `distinct(A, B, C)`
- Quantifiers: `all X in group: <expr>`, `any X in group: <expr>`

---

## Building & Running

*Think* is implemented in pure, zero-dependency Rust.

```bash
# Build optimized binary
cargo build --release

# Run the original README test script (automatically summarizes inferred relations!)
./target/release/think think-files/test.th

# Run example scripts
./target/release/think examples/01_family_tree.th
./target/release/think examples/02_company_hierarchy.th
./target/release/think examples/03_logic_puzzle.th
./target/release/think examples/04_access_control.th

# Launch the interactive REPL (optionally preloading a script)
./target/release/think -i think-files/test.th

# Run test suite
cargo test
```

## Editor Support (Helix / Tree-sitter)

A Tree-sitter grammar and Helix query suite (`highlights`, `indents`, `textobjects`, `tags`, `rainbows`) live in `editor/tree-sitter-think/`. To install or update Helix support:

```bash
./editor/install-helix.sh
```

