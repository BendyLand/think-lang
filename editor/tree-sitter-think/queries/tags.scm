(action_rule
  action: (identifier) @name) @definition.function

(solve_stmt
  action: (identifier) @name) @definition.function

(concept_rule
  name: (identifier) @name) @definition.type

(compose_rule
  name: (identifier) @name) @definition.type

(data_decl
  name: (identifier) @name) @definition.type

(named_set
  name: (identifier) @name) @definition.constant

(query_assign
  name: (identifier) @name) @definition.constant

(action_call
  action: (identifier) @name) @reference.call
