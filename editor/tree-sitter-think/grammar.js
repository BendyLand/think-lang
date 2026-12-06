// Standard Tree-sitter grammar specification for Think (.th)
module.exports = grammar({
  name: "think",

  extras: ($) => [/\s/, $.comment, $.shebang],

  word: ($) => $.identifier,

  rules: {
    source_file: ($) => repeat($._statement),

    _statement: ($) =>
      seq(
        choice(
          $.use_stmt,
          $.trait_stmt,
          $.without_stmt,
          $.given_stmt,
          $.solve_stmt,
          $.data_decl,
          $.fact_stmt,
          $.ordered_group,
          $.set_group,
          $.named_set,
          $.query_assign,
          $.compose_rule,
          $.concept_rule,
          $.action_rule,
          $.action_fact,
          $.check_stmt,
          $.explain_stmt,
          $.assert_stmt,
          $.find_query,
          $.possible_stmt,
        ),
        optional(";"),
      ),

    shebang: (_) => token(seq("#!", /[^\n]*/)),
    comment: (_) => token(seq("#", /[^\n]*/)),
    string: (_) => token(seq('"', repeat(choice(/[^"\\\n]/, /\\./)), '"')),
    identifier: (_) => token(/[A-Za-z0-9_]+(-[A-Za-z0-9_]+)*/),

    _atom: ($) => choice($.identifier, $.string),

    use_stmt: ($) => seq("use", field("path", $._atom)),

    trait_stmt: ($) =>
      seq(
        choice("symmetric", "transitive"),
        choice(
          $.label_set,
          seq($._atom, repeat(seq(",", $._atom))),
        ),
      ),

    without_stmt: ($) =>
      seq(
        "without",
        choice(
          seq(field("target", $._atom), "<-", field("value", $._fact_rhs)),
          seq(field("action", $._atom), ":", field("args", $.arrow_chain)),
        ),
      ),

    given_stmt: ($) =>
      seq(
        "given",
        optional(choice($.fact_stmt, $.without_stmt, $.action_fact)),
        "{",
        repeat1($._statement),
        "}",
      ),

    solve_stmt: ($) =>
      seq(
        "solve",
        field("action", $._atom),
        ":",
        field("domain", $._atom),
        "->",
        optional("distinct"),
        field("codomain", $._atom),
        optional(seq("where", $._expr)),
      ),

    data_decl: ($) => field("name", $._atom),

    fact_stmt: ($) =>
      seq(field("target", $._atom), "<-", field("value", $._fact_rhs)),

    _fact_rhs: ($) => choice($.label_set, $.composite_rhs, $._atom),

    composite_rhs: ($) => seq($._atom, repeat1(seq("+", $._atom))),

    label_set: ($) =>
      seq("{", $._atom, repeat(seq(optional(","), $._atom)), optional(","), "}"),

    group_item: ($) =>
      seq(
        field("target", $._atom),
        optional(seq("<-", field("value", $._fact_rhs))),
      ),

    ordered_group: ($) =>
      seq(
        "[",
        $.group_item,
        repeat(seq(optional(","), $.group_item)),
        optional(","),
        "]",
        optional(seq("<-", field("value", $._fact_rhs))),
      ),

    set_group: ($) =>
      seq(
        "{",
        $.group_item,
        repeat(seq(optional(","), $.group_item)),
        optional(","),
        "}",
        optional(seq("<-", field("value", $._fact_rhs))),
      ),

    named_set: ($) => seq(field("name", $._atom), "=", $._set_expr),

    _set_expr: ($) => choice($.label_set, $.set_binary_expr),

    set_binary_expr: ($) =>
      choice(
        prec.left(1, seq($._set_operand, choice("|", "\\"), $._set_operand)),
        prec.left(2, seq($._set_operand, "&", $._set_operand)),
      ),

    _set_operand: ($) =>
      choice($.label_set, $._atom, seq("(", $.set_binary_expr, ")")),

    query_assign: ($) => seq(field("name", $._atom), "=", $.find_query),

    compose_part: ($) => seq(optional("distinct"), field("label", $._atom)),

    compose_rule: ($) =>
      seq(
        field("name", $._atom),
        "=",
        $.compose_part,
        repeat1(seq("+", $.compose_part)),
      ),

    concept_rule: ($) => seq(field("name", $._atom), "=", $._expr),

    arrow_slot: ($) => choice($._atom, $.label_set),
    arrow_chain: ($) => seq($.arrow_slot, repeat(seq("->", $.arrow_slot))),

    action_rule: ($) =>
      seq(
        field("action", $._atom),
        ":",
        field("params", $.arrow_chain),
        "=",
        $._expr,
      ),

    action_fact: ($) =>
      seq(field("action", $._atom), ":", field("args", $.arrow_chain)),

    check_stmt: ($) => seq(choice("?", "check"), $._expr),
    explain_stmt: ($) => seq("explain", $._expr),
    assert_stmt: ($) => seq("assert", $._expr),
    possible_stmt: ($) => seq("possible", field("target", $._atom)),

    var_spec: ($) =>
      seq(
        field("var", $._atom),
        optional(seq(choice("in", "from"), field("domain", $._atom))),
      ),

    find_query: ($) =>
      seq(
        choice("find", "select"),
        $.var_spec,
        repeat(seq(",", $.var_spec)),
        optional(seq("where", $._expr)),
      ),

    _expr: ($) => choice($.quantifier_expr, $._implies_expr),

    quantifier_expr: ($) =>
      seq(
        choice("all", "any", "no", "none", "one"),
        field("var", $._atom),
        optional(seq(choice("in", "from"), field("domain", $._atom))),
        ":",
        $._expr,
      ),

    _implies_expr: ($) =>
      choice(
        $._or_expr,
        alias(seq($._or_expr, "=>", $._implies_expr), $.binary_expr),
      ),

    _or_expr: ($) =>
      choice(
        $._and_expr,
        alias(seq($._or_expr, choice("or", "xor"), $._and_expr), $.binary_expr),
      ),

    _and_expr: ($) =>
      choice(
        $._not_expr,
        alias(seq($._and_expr, "and", $._not_expr), $.binary_expr),
      ),

    _not_expr: ($) => choice($.unary_expr, $._primary_expr),
    unary_expr: ($) => seq("not", $._not_expr),

    _primary_expr: ($) =>
      choice(
        $.paren_expr,
        $.contradicts_expr,
        $.distinct_expr,
        $.subject_order_expr,
        $.action_call,
        $.compare_expr,
        $._atom,
      ),

    paren_expr: ($) => seq("(", $._expr, ")"),

    contradicts_expr: ($) => seq("contradicts", "{", repeat1($._statement), "}"),

    distinct_expr: ($) =>
      seq("distinct", "(", $._atom, repeat(seq(",", $._atom)), ")"),

    subject_order_expr: ($) =>
      seq(choice("<", ">", "<=", ">="), field("right", $._atom)),

    action_call: ($) =>
      choice(
        seq(field("action", $._atom), ":", $._atom, repeat(seq("->", $._atom))),
        seq(field("action", $._atom), "(", $._atom, repeat(seq(",", $._atom)), ")"),
      ),

    compare_expr: ($) =>
      seq(
        field("left", $._atom),
        choice(
          "==",
          "!=",
          "<",
          ">",
          "<=",
          ">=",
          "in",
          seq("not", "in"),
          "is",
          seq("is", "not"),
        ),
        field("right", $._atom),
      ),
  },
});
