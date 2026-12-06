(action_rule) @function.around
(concept_rule) @function.around
(compose_rule) @function.around
(solve_stmt) @function.around
(given_stmt) @function.around

(ordered_group) @class.around
(set_group) @class.around
(named_set) @class.around
(find_query) @class.around

(group_item) @parameter.inside
(arrow_slot) @parameter.inside
(var_spec) @parameter.inside

(comment) @comment.inside
(comment)+ @comment.around
