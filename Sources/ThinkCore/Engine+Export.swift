extension Engine {
    // MARK: - Knowledge Base Summary, JSON, Mermaid & DOT Exporters

    public mutating func formatSummary() throws(Diagnostic) -> String {
        try ensureMaterialized()
        var out = ""

        var dataList = Array(rawData)
        let entityPositions = Dictionary(
            uniqueKeysWithValues: entities.enumerated().map { ($1, $0) }
        )
        dataList.sort { (entityPositions[$0] ?? 0) < (entityPositions[$1] ?? 0) }
        if !dataList.isEmpty {
            out += "Data: \(dataList.joined(separator: ", "))\n"
        }

        if !variables.isEmpty {
            out += "\nVariables:\n"
            for v in variables {
                let tags = (lineage[v] ?? []).filter { $0 != v }.sorted()
                let compStr =
                    components[v].map { " [composed of: \($0.joined(separator: " + "))]" } ?? ""
                if tags.isEmpty {
                    out += "  • \(v)\(compStr)\n"
                }
                else {
                    out += "  • \(v) <- { \(tags.joined(separator: ", ")) }\(compStr)\n"
                }
            }
        }

        if !namedSets.isEmpty {
            out += "\nSets:\n"
            for name in namedSets.keys.sorted() {
                let members = namedSets[name] ?? []
                out += "  • \(name) = { \(members.joined(separator: ", ")) }\n"
            }
        }

        if !orderings.isEmpty {
            out += "\nOrderings:\n"
            for grp in orderings {
                out += "  • [ \(grp.items.joined(separator: " < ")) ]\n"
            }
        }

        if !constraints.isEmpty {
            out += "\nConstraints (verified ✓):\n"
            for c in constraints {
                out += "  ✓ \(c.target) = \(c.expr)\n"
            }
        }

        if !composeRules.isEmpty {
            out += "\nComposition Rules:\n"
            for name in composeRules.keys.sorted() {
                let (parts, _) = composeRules[name]!
                let rhs = parts.map { $0.distinct ? "distinct \($0.label)" : $0.label }
                out += "  • \(name) = \(rhs.joined(separator: " + "))\n"
            }
        }

        let actKeys = actionCache.keys.sorted()
        if !actKeys.isEmpty {
            out += "\nInferred Relations:\n"
            let dom = domainEntities()
            for key in actKeys {
                let traitBadge: String
                if let ts = actionTraits[key.name], !ts.isEmpty {
                    traitBadge = ", \(ts.map(\.description).sorted().joined(separator: ", "))"
                }
                else {
                    traitBadge = ""
                }
                out += "  \(key.name) (arity \(key.arity)\(traitBadge)):\n"
                let pairs = try collectRelationTuples(name: key.name, arity: key.arity, domain: dom)
                if pairs.isEmpty {
                    out += "    (no matching tuples)\n"
                }
                else {
                    for p in pairs {
                        out += "    • \(p.joined(separator: " -> "))\n"
                    }
                }
            }
        }

        return out.trimmingTrailingWhitespace()
    }

    package func collectRelationTuples(
        name: String,
        arity: Int,
        domain: [String]
    ) throws(Diagnostic) -> [[String]] {
        var tuples: [[String]] = []
        if saturatingPow(domain.count, arity) <= 5_000 {
            for tup in powerTuples(domain: domain, arity: arity) {
                if try evalAction(name: name, args: tup) {
                    tuples.append(tup)
                }
            }
        }
        else if let cached = actionCache[ActionKey(name: name, arity: arity)] {
            tuples = cached.sorted { $0.lexicographicallyPrecedes($1) }
        }
        return tuples
    }

    public mutating func kbToJSON() throws(Diagnostic) -> JSONValue {
        try ensureMaterialized()
        let entityPositions = Dictionary(
            uniqueKeysWithValues: entities.enumerated().map { ($1, $0) }
        )
        let dataList = rawData.sorted { (entityPositions[$0] ?? 0) < (entityPositions[$1] ?? 0) }

        let varsEntries: [JSONEntry] = variables.map { v in
            let tags = (lineage[v] ?? []).filter { $0 != v }.sorted()
            return JSONEntry(v, .array(tags.map { .string($0) }))
        }

        let setsEntries: [JSONEntry] = namedSets.keys.sorted().map { n in
            JSONEntry(n, .array((namedSets[n] ?? []).map { .string($0) }))
        }

        let orderingsArr: [JSONValue] = orderings.map { g in
            .array(g.items.map { .string($0) })
        }

        var relationsEntries: [JSONEntry] = []
        let dom = domainEntities()
        for key in actionCache.keys.sorted() {
            let tuples = try collectRelationTuples(name: key.name, arity: key.arity, domain: dom)
            relationsEntries.append(
                JSONEntry(
                    key.name,
                    .array(tuples.map { .array($0.map { .string($0) }) })
                )
            )
        }

        return .obj([
            ("data", .array(dataList.map { .string($0) })),
            ("variables", .object(varsEntries)),
            ("sets", .object(setsEntries)),
            ("orderings", .array(orderingsArr)),
            ("relations", .object(relationsEntries)),
        ])
    }

    public mutating func formatMermaid() throws(Diagnostic) -> String {
        try ensureMaterialized()
        var out = "flowchart LR\n"
        var nodeIDs: [String: String] = [:]

        for (idx, ent) in entities.enumerated() {
            let id = "n\(idx)"
            let escaped = ent.replacingOccurrences(of: "\"", with: "\\\"")
            if rawData.contains(ent) {
                out += "  \(id)([\"\(escaped)\"])\n"
            }
            else {
                out += "  \(id)[\"\(escaped)\"]\n"
            }
            nodeIDs[ent] = id
        }

        for ent in entities {
            if let parents = directParents[ent] {
                for p in parents {
                    if let u = nodeIDs[ent], let v = nodeIDs[p] {
                        out += "  \(u) -->|\"<-\"| \(v)\n"
                    }
                }
            }
            if let comps = components[ent] {
                for c in comps {
                    if let u = nodeIDs[c], let v = nodeIDs[ent] {
                        out += "  \(u) -.->|\"+\"| \(v)\n"
                    }
                }
            }
        }

        for grp in orderings where grp.items.count >= 2 {
            for i in 0..<(grp.items.count - 1) {
                if let u = nodeIDs[grp.items[i]], let v = nodeIDs[grp.items[i + 1]] {
                    out += "  \(u) -.->|\"<\"| \(v)\n"
                }
            }
        }

        let dom = domainEntities()
        for key in actionCache.keys.sorted() where key.arity == 2 {
            let escRel = key.name.replacingOccurrences(of: "\"", with: "\\\"")
            for tup in try collectRelationTuples(name: key.name, arity: 2, domain: dom) {
                if let u = nodeIDs[tup[0]], let v = nodeIDs[tup[1]] {
                    out += "  \(u) ==>|\"\(escRel)\"| \(v)\n"
                }
            }
        }

        return out.trimmingTrailingWhitespace()
    }

    public mutating func formatDot() throws(Diagnostic) -> String {
        try ensureMaterialized()
        var out = "digraph ThinkKB {\n  rankdir=LR;\n  node [fontname=\"monospace\"];\n"

        for ent in entities {
            let esc = ent.replacingOccurrences(of: "\"", with: "\\\"")
            let shape = rawData.contains(ent) ? "ellipse" : "box"
            out += "  \"\(esc)\" [shape=\(shape)];\n"
        }

        for ent in entities {
            let u = ent.replacingOccurrences(of: "\"", with: "\\\"")
            if let parents = directParents[ent] {
                for p in parents {
                    let v = p.replacingOccurrences(of: "\"", with: "\\\"")
                    out += "  \"\(u)\" -> \"\(v)\" [label=\"<-\", style=dashed];\n"
                }
            }
            if let comps = components[ent] {
                for c in comps {
                    let cu = c.replacingOccurrences(of: "\"", with: "\\\"")
                    out += "  \"\(cu)\" -> \"\(u)\" [label=\"+\", style=dotted];\n"
                }
            }
        }

        for grp in orderings where grp.items.count >= 2 {
            for i in 0..<(grp.items.count - 1) {
                let u = grp.items[i].replacingOccurrences(of: "\"", with: "\\\"")
                let v = grp.items[i + 1].replacingOccurrences(of: "\"", with: "\\\"")
                out +=
                    "  \"\(u)\" -> \"\(v)\" [label=\"<\", color=\"gray50\", style=dotted];\n"
            }
        }

        let dom = domainEntities()
        for key in actionCache.keys.sorted() where key.arity == 2 {
            let rel = key.name.replacingOccurrences(of: "\"", with: "\\\"")
            for tup in try collectRelationTuples(name: key.name, arity: 2, domain: dom) {
                let u = tup[0].replacingOccurrences(of: "\"", with: "\\\"")
                let v = tup[1].replacingOccurrences(of: "\"", with: "\\\"")
                out += "  \"\(u)\" -> \"\(v)\" [label=\"\(rel)\"];\n"
            }
        }

        out.append("}")
        return out
    }

    // MARK: - Editor / LSP Inspection Helpers

    public mutating func describeSymbolMarkdown(_ sym: String) -> String? {
        try? ensureMaterialized()
        var sections: [String] = []

        if let members = namedSets[sym] {
            let preview =
                members.isEmpty ? "(empty)" : "`{ \(members.joined(separator: ", ")) }`"
            sections.append("**Set** `\(sym)` (\(members.count) members)\n\n\(preview)")
        }

        if let (parts, _) = composeRules[sym] {
            let rhs = parts.map { $0.distinct ? "distinct \($0.label)" : $0.label }
            sections.append("**Composition Rule** `\(sym) = \(rhs.joined(separator: " + "))`")
        }

        if let (expr, _) = derivedConcepts[sym] {
            let matches = domain(for: sym)
            let matchStr = matches.isEmpty ? "none" : matches.joined(separator: ", ")
            sections.append(
                "**Derived Concept** `\(sym) = \(expr)`\n\nMatching instances (\(matches.count)): `\(matchStr)`"
            )
        }

        if entitySet.contains(sym) {
            let badge = rawData.contains(sym) ? "Data" : "Entity"
            var details = "**\(badge)** `\(sym)`"
            if let lin = lineage[sym] {
                let tags = lin.filter { $0 != sym }.sorted()
                if !tags.isEmpty {
                    details += "\n\n- **Lineage**: `{ \(tags.joined(separator: ", ")) }`"
                }
            }
            if let comps = components[sym] {
                details += "\n- **Composed of**: `\(comps.joined(separator: " + "))`"
            }
            for grp in orderings {
                if let r = rankInGroup(entity: sym, group: grp) {
                    details +=
                        "\n- **Ordering**: rank \(r + 1) of \(grp.items.count) in `[ \(grp.items.joined(separator: " < ")) ]`"
                }
            }
            let isParentTarget = directParents.values.contains { $0.contains(sym) }
            if rawData.contains(sym) || isParentTarget {
                let instances = variables.filter { $0 != sym && entityMatches(subject: $0, target: sym) }
                if !instances.isEmpty {
                    details +=
                        "\n- **Instances (\(instances.count))**: `\(instances.joined(separator: ", "))`"
                }
            }
            for c in constraints where c.target == sym {
                details += "\n- **Constraint**: `\(sym) = \(c.expr)`"
            }
            sections.append(details)
        }

        let arities = Set(
            (Array(actionFacts.keys) + Array(actionRules.keys))
                .filter { $0.name == sym }
                .map(\.arity)
        ).sorted()

        for arity in arities {
            var details = "**Action** `\(sym)` (arity \(arity))"
            if let traits = actionTraits[sym], !traits.isEmpty {
                details += " — *\(traits.map(\.description).sorted().joined(separator: ", "))*"
            }
            if let rules = actionRules[ActionKey(name: sym, arity: arity)] {
                for r in rules {
                    details +=
                        "\n\n```think\n\(sym): \(r.params.joined(separator: " -> ")) = \(r.body)\n```"
                }
            }
            let dom = domainEntities()
            if let tuples = try? collectRelationTuples(name: sym, arity: arity, domain: dom),
                !tuples.isEmpty
            {
                let preview = tuples.prefix(8).map { "`\($0.joined(separator: " -> "))`" }
                let suffix = tuples.count > 8 ? ", … (\(tuples.count) total)" : ""
                details += "\n\n**Inferred**: \(preview.joined(separator: ", "))\(suffix)"
            }
            sections.append(details)
        }

        return sections.isEmpty ? nil : sections.joined(separator: "\n\n---\n\n")
    }

    public func completionItems() -> [(label: String, kind: DefKind, detail: String)] {
        var items: [(label: String, kind: DefKind, detail: String)] = []
        var seen: Set<String> = []

        for d in rawData where seen.insert(d).inserted {
            items.append((d, .data, "raw data"))
        }
        for v in variables where seen.insert(v).inserted {
            items.append((v, .variable, "entity / variable"))
        }
        for s in namedSets.keys where seen.insert(s).inserted {
            items.append((s, .set, "named set"))
        }
        for c in derivedConcepts.keys where seen.insert(c).inserted {
            items.append((c, .concept, "derived concept"))
        }
        for r in composeRules.keys where seen.insert(r).inserted {
            items.append((r, .compose, "composition rule"))
        }
        for key in (Array(actionFacts.keys) + Array(actionRules.keys)).sorted() {
            if seen.insert(key.name).inserted {
                items.append((key.name, .action, "action (arity \(key.arity))"))
            }
        }

        items.sort { $0.label < $1.label }
        return items
    }
}
