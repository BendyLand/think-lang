#!/bin/bash
set -e

./think think-files/test.th
./think examples/01_family_tree.th
./think examples/02_company_hierarchy.th
./think examples/03_logic_puzzle.th
./think examples/04_access_control.th
./think examples/05_what_if_scenarios.th
./think examples/06_graph_coloring_and_scheduling.th

# Or drop into the interactive REPL preloaded with a script:
# ./think -i think-files/test.th
