; Base identifier fallback
(identifier) @variable

; Comments & Strings
(shebang) @keyword.directive
(comment) @comment.line
(string) @string

; Punctuation & Brackets
[
  ":"
  ","
  ";"
] @punctuation.delimiter

[
  "["
  "]"
  "{"
  "}"
  "("
  ")"
] @punctuation.bracket

; Operators & Arrows
[
  "<-"
  "->"
  "=>"
  "=="
  "!="
  "<="
  ">="
  "<"
  ">"
  "="
  "+"
  "|"
  "&"
  "\\"
] @operator

; Logical Connectives & Quantifiers
[
  "and"
  "or"
  "not"
  "xor"
  "in"
  "is"
  "from"
] @keyword.operator

[
  "all"
  "any"
  "no"
  "none"
  "one"
] @keyword.control.repeat

[
  "distinct"
  "symmetric"
  "transitive"
] @keyword.modifier

(distinct_expr "distinct" @function.builtin)
(contradicts_expr "contradicts" @function.builtin)

; Imports, Hypotheticals, Solver & Query Directives
"use" @keyword.control.import

[
  "find"
  "select"
  "where"
  "solve"
  "given"
  "without"
  "check"
  "explain"
  "assert"
  "possible"
  "?"
] @keyword.control

; Uppercase-initial symbols (`A`, `B`, `Who`, `_`) are logic variables
((identifier) @variable.parameter
  (#match? @variable.parameter "^[A-Z_]"))

; Raw data declarations (`employer`, `employee`)
(data_decl
  name: (identifier) @type.definition)

; Labels/domains on RHS of `<-`, `in`, `from`, `solve`, and `+` compositions
(fact_stmt
  target: (identifier) @variable
  value: (identifier) @type)

(without_stmt
  target: (identifier) @variable
  value: (identifier) @type)

(group_item
  target: (identifier) @variable
  value: (identifier) @type)

(ordered_group
  value: (identifier) @type)

(set_group
  value: (identifier) @type)

(compose_part
  label: (identifier) @type)

(var_spec
  domain: (identifier) @type)

(quantifier_expr
  domain: (identifier) @type)

(solve_stmt
  action: (identifier) @function
  domain: (identifier) @type
  codomain: (identifier) @type)

(possible_stmt
  target: (identifier) @type)

; Sets, composition rules, and concept/constraint definitions (`=`)
(named_set
  name: (identifier) @constant)

(query_assign
  name: (identifier) @constant)

(compose_rule
  name: (identifier) @type.definition)

(concept_rule
  name: (identifier) @type.definition)

; Bound parameters in queries, quantifiers, and action rules
(var_spec
  var: (identifier) @variable.parameter)

(quantifier_expr
  var: (identifier) @variable.parameter)

(action_rule
  params: (arrow_chain
    (arrow_slot
      (identifier) @variable.parameter)))

; Action definitions, facts, traits, retractions, and calls
(action_rule
  action: (identifier) @function)

(action_fact
  action: (identifier) @function)

(without_stmt
  action: (identifier) @function)

(trait_stmt
  (identifier) @function)

(action_call
  action: (identifier) @function)
