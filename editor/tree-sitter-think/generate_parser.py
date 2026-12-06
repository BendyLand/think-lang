#!/usr/bin/env python3
"""
Deterministic LALR(1) -> Tree-sitter C parser generator (ABI v14) for Think (.th).

Generates `src/parser.c` with zero external dependencies so the grammar can be
built and modified completely offline without requiring npm / tree-sitter-cli.
"""

from collections import defaultdict, deque
from pathlib import Path

# ---------------------------------------------------------------------------
# 1. Terminal & Nonterminal Definitions
# ---------------------------------------------------------------------------

# Each terminal: (c_enum_name, ts_name, visible, named)
TERMINALS = [
    ("ts_builtin_sym_end", "end", False, False),
    ("sym_identifier", "identifier", True, True),
    ("sym_string", "string", True, True),
    ("sym_comment", "comment", True, True),
    ("sym_shebang", "shebang", True, True),
    # Keywords
    ("anon_sym_and", "and", True, False),
    ("anon_sym_or", "or", True, False),
    ("anon_sym_not", "not", True, False),
    ("anon_sym_xor", "xor", True, False),
    ("anon_sym_distinct", "distinct", True, False),
    ("anon_sym_in", "in", True, False),
    ("anon_sym_is", "is", True, False),
    ("anon_sym_from", "from", True, False),
    ("anon_sym_all", "all", True, False),
    ("anon_sym_any", "any", True, False),
    ("anon_sym_no", "no", True, False),
    ("anon_sym_none", "none", True, False),
    ("anon_sym_one", "one", True, False),
    ("anon_sym_find", "find", True, False),
    ("anon_sym_select", "select", True, False),
    ("anon_sym_where", "where", True, False),
    ("anon_sym_check", "check", True, False),
    ("anon_sym_explain", "explain", True, False),
    ("anon_sym_assert", "assert", True, False),
    ("anon_sym_possible", "possible", True, False),
    ("anon_sym_use", "use", True, False),
    ("anon_sym_given", "given", True, False),
    ("anon_sym_without", "without", True, False),
    ("anon_sym_contradicts", "contradicts", True, False),
    ("anon_sym_solve", "solve", True, False),
    ("anon_sym_symmetric", "symmetric", True, False),
    ("anon_sym_transitive", "transitive", True, False),
    # Operators & punctuation
    ("anon_sym_LT_DASH", "<-", True, False),
    ("anon_sym_DASH_GT", "->", True, False),
    ("anon_sym_EQ_GT", "=>", True, False),
    ("anon_sym_EQ_EQ", "==", True, False),
    ("anon_sym_BANG_EQ", "!=", True, False),
    ("anon_sym_LT_EQ", "<=", True, False),
    ("anon_sym_GT_EQ", ">=", True, False),
    ("anon_sym_LT", "<", True, False),
    ("anon_sym_GT", ">", True, False),
    ("anon_sym_EQ", "=", True, False),
    ("anon_sym_PLUS", "+", True, False),
    ("anon_sym_PIPE", "|", True, False),
    ("anon_sym_AMP", "&", True, False),
    ("anon_sym_BSLASH", "\\", True, False),
    ("anon_sym_COLON", ":", True, False),
    ("anon_sym_QMARK", "?", True, False),
    ("anon_sym_COMMA", ",", True, False),
    ("anon_sym_SEMI", ";", True, False),
    ("anon_sym_LBRACK", "[", True, False),
    ("anon_sym_RBRACK", "]", True, False),
    ("anon_sym_LBRACE", "{", True, False),
    ("anon_sym_RBRACE", "}", True, False),
    ("anon_sym_LPAREN", "(", True, False),
    ("anon_sym_RPAREN", ")", True, False),
]

KEYWORDS = {
    "and": "anon_sym_and",
    "or": "anon_sym_or",
    "not": "anon_sym_not",
    "xor": "anon_sym_xor",
    "distinct": "anon_sym_distinct",
    "in": "anon_sym_in",
    "is": "anon_sym_is",
    "from": "anon_sym_from",
    "all": "anon_sym_all",
    "any": "anon_sym_any",
    "no": "anon_sym_no",
    "none": "anon_sym_none",
    "one": "anon_sym_one",
    "find": "anon_sym_find",
    "select": "anon_sym_select",
    "where": "anon_sym_where",
    "check": "anon_sym_check",
    "explain": "anon_sym_explain",
    "assert": "anon_sym_assert",
    "possible": "anon_sym_possible",
    "use": "anon_sym_use",
    "given": "anon_sym_given",
    "without": "anon_sym_without",
    "contradicts": "anon_sym_contradicts",
    "solve": "anon_sym_solve",
    "symmetric": "anon_sym_symmetric",
    "transitive": "anon_sym_transitive",
}

NONTERMINALS = [
    ("sym_source_file", "source_file", True, True),
    ("sym__stmt_list", "_stmt_list", False, False),
    ("sym__stmt", "_stmt", False, False),
    ("sym__core_stmt", "_core_stmt", False, False),
    ("sym__atom", "_atom", False, False),
    ("sym_use_stmt", "use_stmt", True, True),
    ("sym_trait_stmt", "trait_stmt", True, True),
    ("sym_without_stmt", "without_stmt", True, True),
    ("sym_given_stmt", "given_stmt", True, True),
    ("sym_solve_stmt", "solve_stmt", True, True),
    ("sym_data_decl", "data_decl", True, True),
    ("sym_fact_stmt", "fact_stmt", True, True),
    ("sym__fact_rhs", "_fact_rhs", False, False),
    ("sym_composite_rhs", "composite_rhs", True, True),
    ("sym__plus_atoms", "_plus_atoms", False, False),
    ("sym_label_set", "label_set", True, True),
    ("sym__atom_items", "_atom_items", False, False),
    ("sym_group_item", "group_item", True, True),
    ("sym__group_items", "_group_items", False, False),
    ("sym_ordered_group", "ordered_group", True, True),
    ("sym_set_group", "set_group", True, True),
    ("sym_named_set", "named_set", True, True),
    ("sym__set_union", "_set_union", False, False),
    ("sym__set_inter", "_set_inter", False, False),
    ("sym__set_atom", "_set_atom", False, False),
    ("sym_set_union_expr", "set_union_expr", True, True),
    ("sym_set_inter_expr", "set_inter_expr", True, True),
    ("sym_query_assign", "query_assign", True, True),
    ("sym_compose_part", "compose_part", True, True),
    ("sym__compose_tail", "_compose_tail", False, False),
    ("sym_compose_rule", "compose_rule", True, True),
    ("sym_concept_rule", "concept_rule", True, True),
    ("sym_arrow_slot", "arrow_slot", True, True),
    ("sym__arrow_items", "_arrow_items", False, False),
    ("sym_arrow_chain", "arrow_chain", True, True),
    ("sym_action_rule", "action_rule", True, True),
    ("sym_action_fact", "action_fact", True, True),
    ("sym_check_stmt", "check_stmt", True, True),
    ("sym_explain_stmt", "explain_stmt", True, True),
    ("sym_assert_stmt", "assert_stmt", True, True),
    ("sym_possible_stmt", "possible_stmt", True, True),
    ("sym_var_spec", "var_spec", True, True),
    ("sym__var_specs", "_var_specs", False, False),
    ("sym_find_query", "find_query", True, True),
    ("sym__expr", "_expr", False, False),
    ("sym_quantifier_expr", "quantifier_expr", True, True),
    ("sym__implies_expr", "_implies_expr", False, False),
    ("sym_implies_expr", "implies_expr", True, True),
    ("sym__or_expr", "_or_expr", False, False),
    ("sym_or_expr", "or_expr", True, True),
    ("sym__and_expr", "_and_expr", False, False),
    ("sym_and_expr", "and_expr", True, True),
    ("sym__not_expr", "_not_expr", False, False),
    ("sym_unary_expr", "unary_expr", True, True),
    ("sym__primary_expr", "_primary_expr", False, False),
    ("sym_paren_expr", "paren_expr", True, True),
    ("sym_contradicts_expr", "contradicts_expr", True, True),
    ("sym_distinct_expr", "distinct_expr", True, True),
    ("sym__comma_atoms", "_comma_atoms", False, False),
    ("sym_subject_order_expr", "subject_order_expr", True, True),
    ("sym_action_call", "action_call", True, True),
    ("sym__call_arrow_args", "_call_arrow_args", False, False),
    ("sym_compare_expr", "compare_expr", True, True),
]

ALL_SYMBOLS = TERMINALS + NONTERMINALS
SYM_ID = {ts_name: idx for idx, (_, ts_name, _, _) in enumerate(ALL_SYMBOLS)}
C_NAME = {idx: c_name for idx, (c_name, _, _, _) in enumerate(ALL_SYMBOLS)}
TOKEN_COUNT = len(TERMINALS)
SYMBOL_COUNT = len(ALL_SYMBOLS)

FIELDS = sorted(["action", "args", "codomain", "domain", "label", "left", "name", "params", "path", "right", "target", "value", "var"])
FIELD_ID = {name: idx + 1 for idx, name in enumerate(FIELDS)}

# ---------------------------------------------------------------------------
# 2. Grammar Productions
# Each item in rhs is either `"sym"` or `("field_name", "sym")`.
# ---------------------------------------------------------------------------

RAW_RULES = [
    # File & statement list
    ("source_file", []),
    ("source_file", ["_stmt_list"]),
    ("_stmt_list", ["_stmt"]),
    ("_stmt_list", ["_stmt_list", "_stmt"]),
    ("_stmt", ["_core_stmt"]),
    ("_stmt", ["_core_stmt", ";"]),

    ("_core_stmt", ["use_stmt"]),
    ("_core_stmt", ["trait_stmt"]),
    ("_core_stmt", ["without_stmt"]),
    ("_core_stmt", ["given_stmt"]),
    ("_core_stmt", ["solve_stmt"]),
    ("_core_stmt", ["data_decl"]),
    ("_core_stmt", ["fact_stmt"]),
    ("_core_stmt", ["ordered_group"]),
    ("_core_stmt", ["set_group"]),
    ("_core_stmt", ["named_set"]),
    ("_core_stmt", ["query_assign"]),
    ("_core_stmt", ["compose_rule"]),
    ("_core_stmt", ["concept_rule"]),
    ("_core_stmt", ["action_rule"]),
    ("_core_stmt", ["action_fact"]),
    ("_core_stmt", ["check_stmt"]),
    ("_core_stmt", ["explain_stmt"]),
    ("_core_stmt", ["assert_stmt"]),
    ("_core_stmt", ["find_query"]),
    ("_core_stmt", ["possible_stmt"]),

    ("_atom", ["identifier"]),
    ("_atom", ["string"]),

    # Imports, Traits, Retractions, Given & Solve
    ("use_stmt", ["use", ("path", "_atom")]),
    ("trait_stmt", ["symmetric", "_comma_atoms"]),
    ("trait_stmt", ["symmetric", "label_set"]),
    ("trait_stmt", ["transitive", "_comma_atoms"]),
    ("trait_stmt", ["transitive", "label_set"]),
    ("without_stmt", ["without", ("target", "_atom"), "<-", ("value", "_fact_rhs")]),
    ("without_stmt", ["without", ("action", "_atom"), ":", ("args", "arrow_chain")]),
    ("given_stmt", ["given", "{", "_stmt_list", "}"]),
    ("given_stmt", ["given", "fact_stmt", "{", "_stmt_list", "}"]),
    ("given_stmt", ["given", "without_stmt", "{", "_stmt_list", "}"]),
    ("solve_stmt", ["solve", ("action", "_atom"), ":", ("domain", "_atom"), "->", ("codomain", "_atom")]),
    ("solve_stmt", ["solve", ("action", "_atom"), ":", ("domain", "_atom"), "->", ("codomain", "_atom"), "where", "_expr"]),
    ("solve_stmt", ["solve", ("action", "_atom"), ":", ("domain", "_atom"), "->", "distinct", ("codomain", "_atom")]),
    ("solve_stmt", ["solve", ("action", "_atom"), ":", ("domain", "_atom"), "->", "distinct", ("codomain", "_atom"), "where", "_expr"]),

    # Data & Facts
    ("data_decl", [("name", "_atom")]),
    ("fact_stmt", [("target", "_atom"), "<-", ("value", "_fact_rhs")]),
    ("_fact_rhs", ["label_set"]),
    ("_fact_rhs", ["composite_rhs"]),
    ("_fact_rhs", ["_atom"]),

    ("composite_rhs", ["_plus_atoms"]),
    ("_plus_atoms", ["_atom", "+", "_atom"]),
    ("_plus_atoms", ["_plus_atoms", "+", "_atom"]),

    ("label_set", ["{", "_atom_items", "}"]),
    ("label_set", ["{", "_atom_items", ",", "}"]),
    ("_atom_items", ["_atom"]),
    ("_atom_items", ["_atom_items", ",", "_atom"]),
    ("_atom_items", ["_atom_items", "_atom"]),

    # Ordered `[ ... ]` & Set `{ ... }` groups
    # Note: to keep `{ a, b } <- x` (set_group) distinct from `label_set` (`{ a, b }` on RHS),
    # `set_group` only occurs at statement top-level!
    ("group_item", [("target", "_atom")]),
    ("group_item", [("target", "_atom"), "<-", ("value", "_fact_rhs")]),
    ("_group_items", ["group_item"]),
    ("_group_items", ["_group_items", ",", "group_item"]),
    ("_group_items", ["_group_items", "group_item"]),

    ("ordered_group", ["[", "_group_items", "]"]),
    ("ordered_group", ["[", "_group_items", ",", "]"]),
    ("ordered_group", ["[", "_group_items", "]", "<-", ("value", "_fact_rhs")]),
    ("ordered_group", ["[", "_group_items", ",", "]", "<-", ("value", "_fact_rhs")]),

    ("set_group", ["{", "_group_items", "}"]),
    ("set_group", ["{", "_group_items", ",", "}"]),
    ("set_group", ["{", "_group_items", "}", "<-", ("value", "_fact_rhs")]),
    ("set_group", ["{", "_group_items", ",", "}", "<-", ("value", "_fact_rhs")]),

    # Assignments (`=`)
    ("named_set", [("name", "_atom"), "=", "label_set"]),
    ("named_set", [("name", "_atom"), "=", "set_union_expr"]),
    ("named_set", [("name", "_atom"), "=", "set_inter_expr"]),
    ("_set_atom", ["label_set"]),
    ("_set_atom", ["_atom"]),
    ("_set_atom", ["(", "set_union_expr", ")"]),
    ("_set_atom", ["(", "set_inter_expr", ")"]),
    ("_set_inter", ["_set_atom"]),
    ("_set_inter", ["set_inter_expr"]),
    ("set_inter_expr", ["_set_inter", "&", "_set_atom"]),
    ("_set_union", ["_set_inter"]),
    ("_set_union", ["set_union_expr"]),
    ("set_union_expr", ["_set_union", "|", "_set_inter"]),
    ("set_union_expr", ["_set_union", "\\", "_set_inter"]),
    ("query_assign", [("name", "_atom"), "=", "find_query"]),

    ("compose_part", [("label", "_atom")]),
    ("compose_part", ["distinct", ("label", "_atom")]),
    ("_compose_tail", ["+", "compose_part"]),
    ("_compose_tail", ["_compose_tail", "+", "compose_part"]),
    ("compose_rule", [("name", "_atom"), "=", "compose_part", "_compose_tail"]),

    ("concept_rule", [("name", "_atom"), "=", "_expr"]),

    # Actions (`:`)
    ("arrow_slot", ["_atom"]),
    ("arrow_slot", ["label_set"]),
    ("_arrow_items", ["arrow_slot"]),
    ("_arrow_items", ["_arrow_items", "->", "arrow_slot"]),
    ("arrow_chain", ["_arrow_items"]),

    ("action_rule", [("action", "_atom"), ":", ("params", "arrow_chain"), "=", "_expr"]),
    ("action_fact", [("action", "_atom"), ":", ("args", "arrow_chain")]),

    # Queries & Directives
    ("check_stmt", ["?", "_expr"]),
    ("check_stmt", ["check", "_expr"]),
    ("explain_stmt", ["explain", "_expr"]),
    ("assert_stmt", ["assert", "_expr"]),
    ("possible_stmt", ["possible", ("target", "_atom")]),

    ("var_spec", [("var", "_atom")]),
    ("var_spec", [("var", "_atom"), "in", ("domain", "_atom")]),
    ("var_spec", [("var", "_atom"), "from", ("domain", "_atom")]),
    ("_var_specs", ["var_spec"]),
    ("_var_specs", ["_var_specs", ",", "var_spec"]),

    ("find_query", ["find", "_var_specs"]),
    ("find_query", ["find", "_var_specs", "where", "_expr"]),
    ("find_query", ["select", "_var_specs"]),
    ("find_query", ["select", "_var_specs", "where", "_expr"]),

    # Expressions
    ("_expr", ["quantifier_expr"]),
    ("_expr", ["_implies_expr"]),

    ("quantifier_expr", ["all", ("var", "_atom"), ":", "_expr"]),
    ("quantifier_expr", ["all", ("var", "_atom"), "in", ("domain", "_atom"), ":", "_expr"]),
    ("quantifier_expr", ["all", ("var", "_atom"), "from", ("domain", "_atom"), ":", "_expr"]),
    ("quantifier_expr", ["any", ("var", "_atom"), ":", "_expr"]),
    ("quantifier_expr", ["any", ("var", "_atom"), "in", ("domain", "_atom"), ":", "_expr"]),
    ("quantifier_expr", ["any", ("var", "_atom"), "from", ("domain", "_atom"), ":", "_expr"]),
    ("quantifier_expr", ["no", ("var", "_atom"), ":", "_expr"]),
    ("quantifier_expr", ["no", ("var", "_atom"), "in", ("domain", "_atom"), ":", "_expr"]),
    ("quantifier_expr", ["no", ("var", "_atom"), "from", ("domain", "_atom"), ":", "_expr"]),
    ("quantifier_expr", ["none", ("var", "_atom"), ":", "_expr"]),
    ("quantifier_expr", ["none", ("var", "_atom"), "in", ("domain", "_atom"), ":", "_expr"]),
    ("quantifier_expr", ["none", ("var", "_atom"), "from", ("domain", "_atom"), ":", "_expr"]),
    ("quantifier_expr", ["one", ("var", "_atom"), ":", "_expr"]),
    ("quantifier_expr", ["one", ("var", "_atom"), "in", ("domain", "_atom"), ":", "_expr"]),
    ("quantifier_expr", ["one", ("var", "_atom"), "from", ("domain", "_atom"), ":", "_expr"]),

    ("_implies_expr", ["_or_expr"]),
    ("_implies_expr", ["implies_expr"]),
    ("implies_expr", ["_or_expr", "=>", "_expr"]),

    ("_or_expr", ["_and_expr"]),
    ("_or_expr", ["or_expr"]),
    ("or_expr", ["_or_expr", "or", "_and_expr"]),
    ("or_expr", ["_or_expr", "xor", "_and_expr"]),

    ("_and_expr", ["_not_expr"]),
    ("_and_expr", ["and_expr"]),
    ("and_expr", ["_and_expr", "and", "_not_expr"]),

    ("_not_expr", ["unary_expr"]),
    ("_not_expr", ["_primary_expr"]),
    ("unary_expr", ["not", "_not_expr"]),

    ("_primary_expr", ["paren_expr"]),
    ("_primary_expr", ["contradicts_expr"]),
    ("_primary_expr", ["distinct_expr"]),
    ("_primary_expr", ["subject_order_expr"]),
    ("_primary_expr", ["action_call"]),
    ("_primary_expr", ["compare_expr"]),
    ("_primary_expr", ["_atom"]),

    ("paren_expr", ["(", "_expr", ")"]),
    ("contradicts_expr", ["contradicts", "{", "_stmt_list", "}"]),

    ("_comma_atoms", ["_atom"]),
    ("_comma_atoms", ["_comma_atoms", ",", "_atom"]),
    ("distinct_expr", ["distinct", "(", "_comma_atoms", ")"]),

    ("subject_order_expr", ["<", ("right", "_atom")]),
    ("subject_order_expr", [">", ("right", "_atom")]),
    ("subject_order_expr", ["<=", ("right", "_atom")]),
    ("subject_order_expr", [">=", ("right", "_atom")]),

    ("_call_arrow_args", ["_atom"]),
    ("_call_arrow_args", ["_call_arrow_args", "->", "_atom"]),
    ("action_call", [("action", "_atom"), ":", "_call_arrow_args"]),
    ("action_call", [("action", "_atom"), "(", "_comma_atoms", ")"]),

    ("compare_expr", [("left", "_atom"), "==", ("right", "_atom")]),
    ("compare_expr", [("left", "_atom"), "!=", ("right", "_atom")]),
    ("compare_expr", [("left", "_atom"), "<", ("right", "_atom")]),
    ("compare_expr", [("left", "_atom"), ">", ("right", "_atom")]),
    ("compare_expr", [("left", "_atom"), "<=", ("right", "_atom")]),
    ("compare_expr", [("left", "_atom"), ">=", ("right", "_atom")]),
    ("compare_expr", [("left", "_atom"), "in", ("right", "_atom")]),
    ("compare_expr", [("left", "_atom"), "not", "in", ("right", "_atom")]),
    ("compare_expr", [("left", "_atom"), "is", ("right", "_atom")]),
    ("compare_expr", [("left", "_atom"), "is", "not", ("right", "_atom")]),
]


class Production:
    def __init__(self, idx, lhs, rhs_syms, field_entries, prod_id):
        self.idx = idx
        self.lhs = lhs
        self.rhs = tuple(rhs_syms)
        self.field_entries = field_entries
        self.prod_id = prod_id


def build_productions():
    # Augmented start rule 0: __accept__ -> source_file
    prods = []
    field_sig_to_id = {(): 0}
    prod_id_slices = [[]]  # prod_id -> list of (field_id, child_idx)

    for idx, (lhs_name, raw_rhs) in enumerate(RAW_RULES, start=1):
        lhs = SYM_ID[lhs_name]
        rhs_syms = []
        fields = []
        for child_idx, elem in enumerate(raw_rhs):
            if isinstance(elem, tuple):
                fname, sname = elem
                rhs_syms.append(SYM_ID[sname])
                fields.append((FIELD_ID[fname], child_idx))
            else:
                rhs_syms.append(SYM_ID[elem])
        sig = tuple(fields)
        if sig not in field_sig_to_id:
            field_sig_to_id[sig] = len(prod_id_slices)
            prod_id_slices.append(list(fields))
        prods.append(Production(idx, lhs, rhs_syms, fields, field_sig_to_id[sig]))

    return prods, prod_id_slices


# ---------------------------------------------------------------------------
# 3. LALR(1) Automaton Construction
# ---------------------------------------------------------------------------

def build_lalr(prods):
    aug_lhs = -1
    aug_prod = Production(0, aug_lhs, [SYM_ID["source_file"]], [], 0)
    all_prods = [aug_prod] + prods

    by_lhs = defaultdict(list)
    for p in all_prods:
        by_lhs[p.lhs].append(p)

    # Nullable & FIRST sets
    nullable = set()
    changed = True
    while changed:
        changed = False
        for p in all_prods:
            if p.lhs not in nullable and all(s in nullable for s in p.rhs):
                nullable.add(p.lhs)
                changed = True

    first = defaultdict(set)
    for s in range(TOKEN_COUNT):
        first[s].add(s)

    changed = True
    while changed:
        changed = False
        for p in all_prods:
            for s in p.rhs:
                before = len(first[p.lhs])
                first[p.lhs].update(first[s])
                if len(first[p.lhs]) > before:
                    changed = True
                if s not in nullable:
                    break

    def first_seq(seq, lookahead_set):
        out = set()
        for s in seq:
            out.update(first[s])
            if s not in nullable:
                return out
        out.update(lookahead_set)
        return out

    # Step 3a: Build LR(0) item cores and merge LR(1) lookaheads by LR(0) core (LALR(1))!
    def closure_lr1(items_dict):
        # items_dict: (prod_idx, dot) -> set of lookahead terminals
        res = {k: set(v) for k, v in items_dict.items()}
        queue = deque(res.keys())
        while queue:
            p_idx, dot = queue.popleft()
            p = all_prods[p_idx]
            if dot < len(p.rhs):
                nxt = p.rhs[dot]
                if nxt >= TOKEN_COUNT:
                    beta = p.rhs[dot + 1 :]
                    la = first_seq(beta, res[(p_idx, dot)])
                    for cp in by_lhs[nxt]:
                        key = (cp.idx, 0)
                        if key not in res:
                            res[key] = set(la)
                            queue.append(key)
                        else:
                            old_len = len(res[key])
                            res[key].update(la)
                            if len(res[key]) > old_len:
                                queue.append(key)
        return res

    # Build canonical LR(0) cores first
    def closure_lr0(core):
        res = set(core)
        queue = deque(core)
        while queue:
            p_idx, dot = queue.popleft()
            p = all_prods[p_idx]
            if dot < len(p.rhs):
                nxt = p.rhs[dot]
                if nxt >= TOKEN_COUNT:
                    for cp in by_lhs[nxt]:
                        item = (cp.idx, 0)
                        if item not in res:
                            res.add(item)
                            queue.append(item)
        return frozenset(res)

    # Note: Tree-sitter uses state 0 for ERROR recovery, and state 1 as initial start state!
    start_core = closure_lr0({(0, 0)})
    cores = [start_core]
    core_to_id = {start_core: 1}  # 1-based! State 0 is reserved error state in Tree-sitter!
    transitions = {}  # (state_id, sym) -> next_state_id

    q = deque([start_core])
    while q:
        c = q.popleft()
        sid = core_to_id[c]
        by_sym = defaultdict(set)
        for p_idx, dot in c:
            p = all_prods[p_idx]
            if dot < len(p.rhs):
                by_sym[p.rhs[dot]].add((p_idx, dot + 1))
        for sym, kernel in sorted(by_sym.items()):
            nxt_core = closure_lr0(kernel)
            if nxt_core not in core_to_id:
                core_to_id[nxt_core] = len(cores) + 1
                cores.append(nxt_core)
                q.append(nxt_core)
            transitions[(sid, sym)] = core_to_id[nxt_core]

    # Propagate LALR(1) lookaheads across states until fixpoint
    state_items = {}
    for idx, c in enumerate(cores, start=1):
        state_items[idx] = {item: set() for item in c}
    state_items[1][(0, 0)].add(0)  # EOF lookahead on augmented start rule

    changed = True
    while changed:
        changed = False
        for sid in range(1, len(cores) + 1):
            closed = closure_lr1(state_items[sid])
            for k, la in closed.items():
                if len(la) > len(state_items[sid][k]):
                    state_items[sid][k].update(la)
                    changed = True
            for (p_idx, dot), la in state_items[sid].items():
                p = all_prods[p_idx]
                if dot < len(p.rhs) and la:
                    nxt_sid = transitions[(sid, p.rhs[dot])]
                    target_key = (p_idx, dot + 1)
                    old_len = len(state_items[nxt_sid][target_key])
                    state_items[nxt_sid][target_key].update(la)
                    if len(state_items[nxt_sid][target_key]) > old_len:
                        changed = True

    # Build action/goto tables and inspect any conflicts!
    state_count = len(cores) + 1  # including state 0
    # action_map[sid][term] -> list of tuples: ('shift', target) | ('reduce', prod) | ('accept',)
    action_map = defaultdict(lambda: defaultdict(list))
    goto_map = defaultdict(dict)
    conflicts = []

    for (sid, sym), nxt_sid in transitions.items():
        if sym < TOKEN_COUNT:
            action_map[sid][sym].append(("shift", nxt_sid))
        else:
            goto_map[sid][sym] = nxt_sid

    for sid in range(1, state_count):
        for (p_idx, dot), la_set in sorted(state_items[sid].items()):
            p = all_prods[p_idx]
            if dot == len(p.rhs):
                for term in sorted(la_set):
                    if p_idx == 0 and term == 0:
                        action_map[sid][term].append(("accept",))
                    elif p_idx > 0:
                        action_map[sid][term].append(("reduce", p))

    for sid in range(1, state_count):
        for term, acts in action_map[sid].items():
            if len(acts) > 1:
                conflicts.append((sid, ALL_SYMBOLS[term][1], acts))

    return state_count, action_map, goto_map, conflicts


# ---------------------------------------------------------------------------
# 4. Emit Tree-sitter ABI v14 `src/parser.c`
# ---------------------------------------------------------------------------

def emit_parser_c(prods, prod_id_slices, state_count, action_map, goto_map) -> str:
    # Build deduplicated `ts_parse_actions`
    # Index 0: empty error entry `{.entry = {.count = 0, .reusable = false}}`
    actions_list = ["  [0] = {.entry = {.count = 0, .reusable = false}},"]
    next_act_idx = 1
    act_sig_to_idx = {}

    def intern_actions(act_tuples, reusable=True):
        nonlocal next_act_idx
        sig = (tuple(act_tuples), reusable)
        if sig in act_sig_to_idx:
            return act_sig_to_idx[sig]
        idx = next_act_idx
        act_sig_to_idx[sig] = idx
        reusable_str = "true" if reusable else "false"
        parts = [f"{{.entry = {{.count = {len(act_tuples)}, .reusable = {reusable_str}}}}}"]
        for act in act_tuples:
            kind = act[0]
            if kind == "shift":
                parts.append(f"SHIFT({act[1]})")
            elif kind == "shift_extra":
                parts.append("SHIFT_EXTRA()")
            elif kind == "accept":
                parts.append("ACCEPT_INPUT()")
            elif kind == "reduce":
                p = act[1]
                parts.append(
                    f"REDUCE({C_NAME[p.lhs]}, {len(p.rhs)}, .production_id = {p.prod_id})"
                )
            elif kind == "recover":
                parts.append("RECOVER()")
        actions_list.append(f"  [{idx}] = " + ", ".join(parts) + ",")
        next_act_idx += 1 + len(act_tuples)
        return idx

    shift_extra_idx = intern_actions([("shift_extra",)], reusable=True)
    recover_idx = intern_actions([("recover",)], reusable=False)

    comment_sym = SYM_ID["comment"]
    shebang_sym = SYM_ID["shebang"]

    lines = []
    lines.append('#include "tree_sitter/parser.h"')
    lines.append("")
    lines.append("#if defined(__GNUC__) || defined(__clang__)")
    lines.append('#pragma GCC diagnostic ignored "-Wmissing-field-initializers"')
    lines.append("#endif")
    lines.append("")
    lines.append("#define LANGUAGE_VERSION 14")
    lines.append(f"#define STATE_COUNT {state_count}")
    lines.append(f"#define LARGE_STATE_COUNT {state_count}")
    lines.append(f"#define SYMBOL_COUNT {SYMBOL_COUNT}")
    lines.append("#define ALIAS_COUNT 0")
    lines.append(f"#define TOKEN_COUNT {TOKEN_COUNT}")
    lines.append("#define EXTERNAL_TOKEN_COUNT 0")
    lines.append(f"#define FIELD_COUNT {len(FIELDS)}")
    lines.append("#define MAX_ALIAS_SEQUENCE_LENGTH 1")
    lines.append(f"#define PRODUCTION_ID_COUNT {len(prod_id_slices)}")
    lines.append("")

    # Symbol enum
    lines.append("enum ts_symbol_identifiers {")
    for idx, (c_name, _, _, _) in enumerate(ALL_SYMBOLS):
        if idx == 0:
            continue
        lines.append(f"  {c_name} = {idx},")
    lines.append("};")
    lines.append("")

    # Symbol names
    lines.append("static const char * const ts_symbol_names[] = {")
    for idx, (c_name, ts_name, _, _) in enumerate(ALL_SYMBOLS):
        escaped = ts_name.replace("\\", "\\\\").replace('"', '\\"')
        key = "ts_builtin_sym_end" if idx == 0 else c_name
        lines.append(f'  [{key}] = "{escaped}",')
    lines.append("};")
    lines.append("")

    # Public symbol map
    lines.append("static const TSSymbol ts_symbol_map[] = {")
    for idx, (c_name, _, _, _) in enumerate(ALL_SYMBOLS):
        key = "ts_builtin_sym_end" if idx == 0 else c_name
        lines.append(f"  [{key}] = {key},")
    lines.append("};")
    lines.append("")

    # Symbol metadata
    lines.append("static const TSSymbolMetadata ts_symbol_metadata[] = {")
    for idx, (c_name, _, visible, named) in enumerate(ALL_SYMBOLS):
        key = "ts_builtin_sym_end" if idx == 0 else c_name
        v_s = "true" if visible else "false"
        n_s = "true" if named else "false"
        lines.append(f"  [{key}] = {{.visible = {v_s}, .named = {n_s}}},")
    lines.append("};")
    lines.append("")

    # Field enum & names
    lines.append("enum ts_field_identifiers {")
    for fname in FIELDS:
        lines.append(f"  field_{fname} = {FIELD_ID[fname]},")
    lines.append("};")
    lines.append("")

    lines.append("static const char * const ts_field_names[] = {")
    lines.append("  [0] = NULL,")
    for fname in FIELDS:
        lines.append(f'  [field_{fname}] = "{fname}",')
    lines.append("};")
    lines.append("")

    # Field map slices & entries
    flat_entries = []
    slice_rows = []
    for pid, entries in enumerate(prod_id_slices):
        start = len(flat_entries)
        length = len(entries)
        slice_rows.append(f"  [{pid}] = {{.index = {start}, .length = {length}}},")
        for fid, child_idx in entries:
            fname = FIELDS[fid - 1]
            flat_entries.append(f"  {{field_{fname}, {child_idx}, false}},")

    lines.append("static const TSFieldMapSlice ts_field_map_slices[PRODUCTION_ID_COUNT] = {")
    lines.extend(slice_rows)
    lines.append("};")
    lines.append("")

    lines.append("static const TSFieldMapEntry ts_field_map_entries[] = {")
    if flat_entries:
        lines.extend(flat_entries)
    else:
        lines.append("  {0, 0, false},")
    lines.append("};")
    lines.append("")

    lines.append("static const TSSymbol ts_alias_sequences[PRODUCTION_ID_COUNT][MAX_ALIAS_SEQUENCE_LENGTH] = {")
    lines.append("  [0] = {0},")
    lines.append("};")
    lines.append("")
    lines.append("static const uint16_t ts_non_terminal_alias_map[] = {")
    lines.append("  0,")
    lines.append("};")
    lines.append("")

    # Primary state IDs & lex modes
    lines.append("static const TSStateId ts_primary_state_ids[STATE_COUNT] = {")
    for sid in range(state_count):
        lines.append(f"  [{sid}] = {sid},")
    lines.append("};")
    lines.append("")

    lines.append("static const TSLexMode ts_lex_modes[STATE_COUNT] = {")
    for sid in range(state_count):
        lines.append(f"  [{sid}] = {{.lex_state = 0}},")
    lines.append("};")
    lines.append("")

    # Hand-written clean C lexer (`ts_lex` + `ts_lex_keywords`)
    lines.append("""\
static bool is_ident_cont(int32_t c) {
  return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9') || c == '_';
}

static bool ts_lex(TSLexer *lexer, TSStateId state) {
  (void)state;
  for (;;) {
    int32_t c = lexer->lookahead;
    if (c == ' ' || c == '\\t' || c == '\\r' || c == '\\n') {
      lexer->advance(lexer, true);
      continue;
    }
    break;
  }

  int32_t c = lexer->lookahead;
  if (c == 0 && lexer->eof(lexer)) {
    lexer->result_symbol = ts_builtin_sym_end;
    lexer->mark_end(lexer);
    return true;
  }

  switch (c) {
    case '#': {
      lexer->advance(lexer, false);
      bool is_shebang = (lexer->lookahead == '!');
      while (lexer->lookahead != 0 && lexer->lookahead != '\\n') {
        lexer->advance(lexer, false);
      }
      lexer->result_symbol = is_shebang ? sym_shebang : sym_comment;
      lexer->mark_end(lexer);
      return true;
    }
    case '"': {
      lexer->advance(lexer, false);
      while (lexer->lookahead != 0 && lexer->lookahead != '\\n') {
        if (lexer->lookahead == '"') {
          lexer->advance(lexer, false);
          lexer->result_symbol = sym_string;
          lexer->mark_end(lexer);
          return true;
        }
        if (lexer->lookahead == '\\\\') {
          lexer->advance(lexer, false);
          if (lexer->lookahead != 0 && lexer->lookahead != '\\n') {
            lexer->advance(lexer, false);
          }
        } else {
          lexer->advance(lexer, false);
        }
      }
      return false;
    }
    case '<':
      lexer->advance(lexer, false);
      if (lexer->lookahead == '-') {
        lexer->advance(lexer, false);
        lexer->result_symbol = anon_sym_LT_DASH;
      } else if (lexer->lookahead == '=') {
        lexer->advance(lexer, false);
        lexer->result_symbol = anon_sym_LT_EQ;
      } else {
        lexer->result_symbol = anon_sym_LT;
      }
      lexer->mark_end(lexer);
      return true;
    case '-':
      lexer->advance(lexer, false);
      if (lexer->lookahead == '>') {
        lexer->advance(lexer, false);
        lexer->result_symbol = anon_sym_DASH_GT;
        lexer->mark_end(lexer);
        return true;
      }
      return false;
    case '=':
      lexer->advance(lexer, false);
      if (lexer->lookahead == '=') {
        lexer->advance(lexer, false);
        lexer->result_symbol = anon_sym_EQ_EQ;
      } else if (lexer->lookahead == '>') {
        lexer->advance(lexer, false);
        lexer->result_symbol = anon_sym_EQ_GT;
      } else {
        lexer->result_symbol = anon_sym_EQ;
      }
      lexer->mark_end(lexer);
      return true;
    case '!':
      lexer->advance(lexer, false);
      if (lexer->lookahead == '=') {
        lexer->advance(lexer, false);
        lexer->result_symbol = anon_sym_BANG_EQ;
        lexer->mark_end(lexer);
        return true;
      }
      return false;
    case '>':
      lexer->advance(lexer, false);
      if (lexer->lookahead == '=') {
        lexer->advance(lexer, false);
        lexer->result_symbol = anon_sym_GT_EQ;
      } else {
        lexer->result_symbol = anon_sym_GT;
      }
      lexer->mark_end(lexer);
      return true;
    case '+':
      lexer->advance(lexer, false);
      lexer->result_symbol = anon_sym_PLUS;
      lexer->mark_end(lexer);
      return true;
    case '|':
      lexer->advance(lexer, false);
      lexer->result_symbol = anon_sym_PIPE;
      lexer->mark_end(lexer);
      return true;
    case '&':
      lexer->advance(lexer, false);
      lexer->result_symbol = anon_sym_AMP;
      lexer->mark_end(lexer);
      return true;
    case '\\\\':
      lexer->advance(lexer, false);
      lexer->result_symbol = anon_sym_BSLASH;
      lexer->mark_end(lexer);
      return true;
    case ':':
      lexer->advance(lexer, false);
      lexer->result_symbol = anon_sym_COLON;
      lexer->mark_end(lexer);
      return true;
    case '?':
      lexer->advance(lexer, false);
      lexer->result_symbol = anon_sym_QMARK;
      lexer->mark_end(lexer);
      return true;
    case ',':
      lexer->advance(lexer, false);
      lexer->result_symbol = anon_sym_COMMA;
      lexer->mark_end(lexer);
      return true;
    case ';':
      lexer->advance(lexer, false);
      lexer->result_symbol = anon_sym_SEMI;
      lexer->mark_end(lexer);
      return true;
    case '[':
      lexer->advance(lexer, false);
      lexer->result_symbol = anon_sym_LBRACK;
      lexer->mark_end(lexer);
      return true;
    case ']':
      lexer->advance(lexer, false);
      lexer->result_symbol = anon_sym_RBRACK;
      lexer->mark_end(lexer);
      return true;
    case '{':
      lexer->advance(lexer, false);
      lexer->result_symbol = anon_sym_LBRACE;
      lexer->mark_end(lexer);
      return true;
    case '}':
      lexer->advance(lexer, false);
      lexer->result_symbol = anon_sym_RBRACE;
      lexer->mark_end(lexer);
      return true;
    case '(':
      lexer->advance(lexer, false);
      lexer->result_symbol = anon_sym_LPAREN;
      lexer->mark_end(lexer);
      return true;
    case ')':
      lexer->advance(lexer, false);
      lexer->result_symbol = anon_sym_RPAREN;
      lexer->mark_end(lexer);
      return true;
    default:
      if (is_ident_cont(c)) {
        char kw_buf[24];
        int kw_len = 0;
        kw_buf[kw_len++] = (char)c;
        lexer->advance(lexer, false);
        lexer->mark_end(lexer);
        for (;;) {
          if (is_ident_cont(lexer->lookahead)) {
            if (kw_len < 23) kw_buf[kw_len++] = (char)lexer->lookahead;
            else kw_len = 24;
            lexer->advance(lexer, false);
            lexer->mark_end(lexer);
          } else if (lexer->lookahead == '-') {
            lexer->advance(lexer, false);
            if (is_ident_cont(lexer->lookahead)) {
              kw_len = 24; // hyphenated words are never keywords
              lexer->advance(lexer, false);
              lexer->mark_end(lexer);
            } else {
              break;
            }
          } else {
            break;
          }
        }
        if (kw_len < 24) {
          kw_buf[kw_len] = '\\0';
""")
    for kw, cname in sorted(KEYWORDS.items()):
        lines.append(f'          if (kw_len == {len(kw)} && __builtin_memcmp(kw_buf, "{kw}", {len(kw)}) == 0) {{')
        lines.append(f"            lexer->result_symbol = {cname};")
        lines.append("            return true;")
        lines.append("          }")
    lines.append("""\
        }
        lexer->result_symbol = sym_identifier;
        return true;
      }
      return false;
  }
}
""")

    # Build `ts_parse_table[LARGE_STATE_COUNT][SYMBOL_COUNT]`
    table_lines = ["static const uint16_t ts_parse_table[LARGE_STATE_COUNT][SYMBOL_COUNT] = {"]
    # State 0: lexical inspection table — lists all valid symbols for error recovery without EOF recover
    table_lines.append("  [0] = {")
    for sym in range(1, TOKEN_COUNT):
        key = C_NAME[sym]
        if sym in (comment_sym, shebang_sym):
            table_lines.append(f"    [{key}] = ACTIONS({shift_extra_idx}),")
        else:
            table_lines.append(f"    [{key}] = ACTIONS({recover_idx}),")
    table_lines.append("  },")

    for sid in range(1, state_count):
        table_lines.append(f"  [{sid}] = {{")
        # Extras allowed in every state
        table_lines.append(f"    [sym_comment] = ACTIONS({shift_extra_idx}),")
        table_lines.append(f"    [sym_shebang] = ACTIONS({shift_extra_idx}),")
        for sym, target_sid in sorted(goto_map[sid].items()):
            table_lines.append(f"    [{C_NAME[sym]}] = STATE({target_sid}),")
        for term, acts in sorted(action_map[sid].items()):
            if term in (comment_sym, shebang_sym):
                continue
            key = "ts_builtin_sym_end" if term == 0 else C_NAME[term]
            act_idx = intern_actions(acts, reusable=True)
            table_lines.append(f"    [{key}] = ACTIONS({act_idx}),")
        table_lines.append("  },")
    table_lines.append("};")
    table_lines.append("")

    # Emit `ts_parse_actions` BEFORE or AFTER `ts_parse_table` (doesn't matter since indices are integers)
    lines.append("static const TSParseActionEntry ts_parse_actions[] = {")
    lines.extend(actions_list)
    lines.append("};")
    lines.append("")
    lines.extend(table_lines)

    lines.append("""\
#ifdef __cplusplus
extern "C" {
#endif
const TSLanguage *tree_sitter_think(void) {
  static const TSLanguage language = {
    .version = LANGUAGE_VERSION,
    .symbol_count = SYMBOL_COUNT,
    .alias_count = ALIAS_COUNT,
    .token_count = TOKEN_COUNT,
    .external_token_count = EXTERNAL_TOKEN_COUNT,
    .state_count = STATE_COUNT,
    .large_state_count = LARGE_STATE_COUNT,
    .production_id_count = PRODUCTION_ID_COUNT,
    .field_count = FIELD_COUNT,
    .max_alias_sequence_length = MAX_ALIAS_SEQUENCE_LENGTH,
    .parse_table = &ts_parse_table[0][0],
    .small_parse_table = NULL,
    .small_parse_table_map = NULL,
    .parse_actions = ts_parse_actions,
    .symbol_names = ts_symbol_names,
    .field_names = ts_field_names,
    .field_map_slices = ts_field_map_slices,
    .field_map_entries = ts_field_map_entries,
    .symbol_metadata = ts_symbol_metadata,
    .public_symbol_map = ts_symbol_map,
    .alias_map = ts_non_terminal_alias_map,
    .alias_sequences = &ts_alias_sequences[0][0],
    .lex_modes = ts_lex_modes,
    .lex_fn = ts_lex,
    .keyword_lex_fn = NULL,
    .keyword_capture_token = 0,
    .primary_state_ids = ts_primary_state_ids,
  };
  return &language;
}
#ifdef __cplusplus
}
#endif
""")

    return "\n".join(lines)


def main():
    prods, prod_id_slices = build_productions()
    state_count, action_map, goto_map, conflicts = build_lalr(prods)
    print(f"States: {state_count}, Productions: {len(prods)}, Conflicts: {len(conflicts)}")
    for sid, term_name, acts in conflicts[:20]:
        desc = [a[0] if a[0] != "reduce" else f"reduce({ALL_SYMBOLS[a[1].lhs][1]})" for a in acts]
        print(f"  conflict in state {sid} on `{term_name}`: {desc}")

    out_path = Path(__file__).parent / "src" / "parser.c"
    c_src = emit_parser_c(prods, prod_id_slices, state_count, action_map, goto_map)
    out_path.write_text(c_src)
    print(f"Wrote {out_path} ({len(c_src)} bytes)")


if __name__ == "__main__":
    main()
