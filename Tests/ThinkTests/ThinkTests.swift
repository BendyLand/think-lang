import Foundation
import Testing
import ThinkCore

private struct TestRunError: Error, CustomStringConvertible {
    let rendered: String
    var description: String { rendered }
}

private func runScript(_ src: String) throws(TestRunError) -> (Engine, [ExecOutput]) {
    let stmts: [Stmt]
    do {
        stmts = try Parser.parse(src)
    }
    catch {
        throw TestRunError(
            rendered: error.render(defaultSourceName: "<test>", defaultSource: src)
        )
    }
    var engine = Engine()
    do {
        let outputs = try engine.executeProgram(stmts)
        return (engine, outputs)
    }
    catch {
        throw TestRunError(
            rendered: error.render(defaultSourceName: "<test>", defaultSource: src)
        )
    }
}

private func runScriptAt(_ src: String, path: String) throws(TestRunError) -> (Engine, [ExecOutput]) {
    let stmts: [Stmt]
    do {
        stmts = try Parser.parse(src)
    }
    catch {
        throw TestRunError(
            rendered: error.render(defaultSourceName: path, defaultSource: src)
        )
    }
    var engine = Engine()
    engine.setCurrentFile(path)
    do {
        let outputs = try engine.executeProgram(stmts)
        return (engine, outputs)
    }
    catch {
        throw TestRunError(
            rendered: error.render(defaultSourceName: path, defaultSource: src)
        )
    }
}

@Suite("Think Language Suite")
struct ThinkTests {
    @Test func readmeExample1CompositionAndDistinct() throws {
        let src = """
            person
            parent <- person
            child  <- person
            child = parent + distinct parent

            alice <- parent
            bob   <- parent
            outsider <- person

            kid   <- alice + bob
            clone <- alice + alice
            pair  <- alice + outsider

            ? kid == child
            ? kid == person
            ? clone == child
            ? pair == child
            possible child
            """
        let (_, outs) = try runScript(src)
        #expect(outs.count == 5)
        if case .checkBool(_, let v0) = outs[0] { #expect(v0 == true) }
        else { Issue.record() }
        if case .checkBool(_, let v1) = outs[1] { #expect(v1 == true) }
        else { Issue.record() }
        if case .checkBool(_, let v2) = outs[2] { #expect(v2 == false) }
        else { Issue.record() }
        if case .checkBool(_, let v3) = outs[3] { #expect(v3 == false) }
        else { Issue.record() }
        if case .possibleResults(_, let combinations) = outs[4] {
            #expect(combinations == [["alice", "bob"]])
        }
        else {
            Issue.record("unexpected output: \(outs[4])")
        }
    }

    @Test func readmeExample2AndOriginalTestFile() throws {
        let testTh = try String(contentsOfFile: "think-files/test.th", encoding: .utf8)
        var (engine, outs) = try runScript(testTh)
        #expect(outs.isEmpty)

        let summary = try engine.formatSummary()
        #expect(summary.contains("company -> associate"))
        #expect(summary.contains("manager -> associate"))

        let queries = try Parser.parse(
            """
            ? pays: company -> associate
            ? pays: company -> company
            ? can_promote: manager -> associate
            ? can_promote: company -> upper-manager
            """
        )
        let qOuts = try engine.executeProgram(queries)
        if case .checkBool(_, let v0) = qOuts[0] { #expect(v0 == true) }
        else { Issue.record() }
        if case .checkBool(_, let v1) = qOuts[1] { #expect(v1 == false) }
        else { Issue.record() }
        if case .checkBool(_, let v2) = qOuts[2] { #expect(v2 == true) }
        else { Issue.record() }
        if case .checkBool(_, let v3) = qOuts[3] { #expect(v3 == false) }
        else { Issue.record() }
    }

    @Test func detectsContradictionOnVariableConstraints() {
        let src = """
            employer
            employee
            employee = not employer

            intern <- employee
            intern <- employer
            """
        do {
            _ = try runScript(src)
            Issue.record("expected contradiction error")
        }
        catch {
            #expect(error.rendered.contains("logical contradiction"))
            #expect(error.rendered.contains("intern"))
        }
    }

    @Test func detectsContradictionOnInvalidExplicitComposite() {
        let src = """
            person
            parent <- person
            child <- person
            child = parent + distinct parent

            alice <- parent
            bad_clone <- child
            bad_clone <- alice + alice
            """
        do {
            _ = try runScript(src)
            Issue.record("expected distinct violation")
        }
        catch {
            #expect(error.rendered.contains("violates composition rule"))
        }
    }

    @Test func handlesLeftRecursionCyclesAndStratifiedNegation() throws {
        let src = """
            { a, b, c, d } <- node
            edge: a -> b
            edge: b -> a
            edge: b -> c

            reaches: A -> B = edge(A, B) or (reaches(A, Z) and edge(Z, B))
            unreachable: A -> B = not reaches(A, B)

            ? reaches: a -> c
            ? reaches: a -> a
            ? reaches: c -> a
            ? unreachable: a -> d
            ? unreachable: a -> c
            """
        let (_, outs) = try runScript(src)
        if case .checkBool(_, let v0) = outs[0] { #expect(v0 == true) }
        else { Issue.record() }
        if case .checkBool(_, let v1) = outs[1] { #expect(v1 == true) }
        else { Issue.record() }
        if case .checkBool(_, let v2) = outs[2] { #expect(v2 == false) }
        else { Issue.record() }
        if case .checkBool(_, let v3) = outs[3] { #expect(v3 == true) }
        else { Issue.record() }
        if case .checkBool(_, let v4) = outs[4] { #expect(v4 == false) }
        else { Issue.record() }
    }

    @Test func multiLevelImplicitOrderingRefinement() throws {
        let src = """
            employee
            [ associate <- employee, manager <- employee ]
            [ junior-associate <- associate, senior-associate <- associate ]

            dan <- junior-associate
            bob <- senior-associate
            carol <- manager

            assert bob > dan
            assert carol > bob
            assert carol > dan
            assert not (dan > bob)
            """
        let (_, outs) = try runScript(src)
        #expect(outs.count == 4)
    }

    @Test func typoDiagnosticsSuggestClosestSymbol() {
        let src = """
            employer
            employee
            [ associate <- employee, upper-manager <- employee ]

            manages: A -> B = A == upper-manger and B == associate
            """
        do {
            _ = try runScript(src)
            Issue.record("expected unknown symbol error")
        }
        catch {
            #expect(error.rendered.contains("unknown data or variable `upper-manger`"))
            #expect(error.rendered.contains("did you mean `upper-manager`?"))
        }
    }

    @Test func shebangAndOpenCheckBindingsAndQueryAssign() throws {
        let src = """
            #!/usr/bin/env think
            role
            [ bronze, silver, gold ] <- role

            beats: A -> B = A > B

            ? beats: silver -> Who

            winners = find X in role where X > bronze
            assert silver in winners and gold in winners and bronze not in winners
            """
        let (_, outs) = try runScript(src)
        if case .checkBindings(_, let vars, let rows) = outs[0] {
            #expect(vars == ["Who"])
            #expect(rows == [["bronze"]])
        }
        else {
            Issue.record("expected checkBindings, got \(outs[0])")
        }
    }

    @Test func hypotheticalGivenWithoutAndContradicts() throws {
        let src = """
            employer
            employee
            [ associate <- employee, manager <- employee, company <- employer ]
            employee = not employer

            alice <- associate
            bob   <- associate
            acme  <- company

            manages: A -> B = A == manager and B == associate

            # Scoped hypothetical with `without` retraction and rollback
            given {
                without alice <- associate
                alice <- manager
                assert manages: alice -> bob
                assert not (manages: alice -> alice)
            }

            # Header-style `given` shorthand
            given bob <- manager {
                assert manages: bob -> alice
            }

            # Base world remains completely unmutated
            assert alice == associate and not (manages: alice -> bob)

            # First-class `contradicts` expression & solver integration
            assert contradicts { alice <- employer }
            assert not contradicts { alice <- manager }

            safe_for_employer = find X where not contradicts { X <- employer }
            assert acme in safe_for_employer and alice not in safe_for_employer
            """
        let (_, outs) = try runScript(src)
        if case .givenResults = outs[0] {}
        else { Issue.record() }
        if case .givenResults = outs[1] {}
        else { Issue.record() }

        let bad = """
            employee
            alice <- employee
            ? contradicts { without alcie <- employee }
            """
        do {
            _ = try runScript(bad)
            Issue.record("typo inside contradicts must error")
        }
        catch {
            #expect(error.rendered.contains("unknown data or variable"))
        }
    }

    @Test func setAlgebraQuantifiersAndRelationalTraits() throws {
        let src = """
            role
            [ intern, eng, lead ] <- role

            alice <- intern
            bob   <- eng
            carol <- lead
            contractor_dan

            staff = { alice, bob, carol }
            all_workers = staff | { contractor_dan }
            seniors = lead
            non_seniors = (all_workers & role) \\ seniors

            assert alice in non_seniors and bob in non_seniors
            assert carol not in non_seniors and contractor_dan not in non_seniors

            # `no` (`none`) and `one` quantifiers
            assert one X in staff: X == lead
            assert no X in non_seniors: X > eng
            assert not (one X in non_seniors: X in role)

            # `symmetric` & `transitive` traits
            symmetric peer
            transitive chain

            peer: alice -> bob
            chain: alice -> bob
            chain: bob -> carol

            assert peer: bob -> alice
            assert chain: alice -> carol
            assert not (chain: carol -> alice)

            explain peer: bob -> alice
            explain chain: alice -> carol
            explain any X in staff: X == lead
            """
        let (_, outs) = try runScript(src)
        let expSym = outs[outs.count - 3].formatHuman()
        let expTrans = outs[outs.count - 2].formatHuman()
        let expWit = outs[outs.count - 1].formatHuman()
        #expect(expSym.contains("symmetric"))
        #expect(expTrans.contains("transitive"))
        #expect(expWit.contains("witness X = carol"))
    }

    @Test func solveSynthesizesRelationsAndDetectsUnsat() throws {
        let src = """
            node
            color
            { n1, n2, n3 } <- node
            { red, blue } <- color

            symmetric edge
            edge: n1 -> n2
            edge: n2 -> n3

            # Path of 3 nodes is 2-colorable
            solve paint: node -> color where
                all A in node: all B in node:
                    edge(A, B) => no C in color: (paint(A, C) and paint(B, C))

            assert any C in color: (paint(n1, C) and paint(n3, C))

            # Adding edge n1 -> n3 creates a triangle (K3), making 2-coloring unsatisfiable
            edge: n1 -> n3
            solve paint_triangle: node -> color where
                all A in node: all B in node:
                    edge(A, B) => no C in color: (paint_triangle(A, C) and paint_triangle(B, C))
            """
        let (_, outs) = try runScript(src)
        if case .solveResults(_, _, _, let pairs) = outs[0] {
            #expect(pairs?.count == 3)
        }
        else {
            Issue.record()
        }
        if case .solveResults(_, _, _, let pairs) = outs[2] {
            #expect(pairs == nil)
        }
        else {
            Issue.record()
        }
    }

    @Test func useImportsAndCycleDetection() throws {
        let tmpDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("think_import_test_\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: tmpDir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: tmpDir) }

        let aPath = tmpDir.appendingPathComponent("a.th")
        let bPath = tmpDir.appendingPathComponent("b.th")

        try "use \"b.th\"\nperson\n".write(to: aPath, atomically: true, encoding: .utf8)
        try "use \"a.th\"\n".write(to: bPath, atomically: true, encoding: .utf8)

        let aSrc = try String(contentsOf: aPath, encoding: .utf8)
        do {
            _ = try runScriptAt(aSrc, path: aPath.path)
            Issue.record("circular import should fail cleanly")
        }
        catch {
            #expect(error.rendered.contains("circular `use` import"))
        }
    }

    @Test func jsonAndGraphExportersAndLSPAnalysis() throws {
        let src = """
            role
            [ associate, manager ] <- role
            alice <- associate
            carol <- manager
            manages: A -> B = A > B
            ? manages: carol -> alice
            """
        var (engine, outs) = try runScript(src)

        let kbJSON = try engine.kbToJSON()
        let outJSON = outs[0].toJSON()
        let payload = JSONValue.obj([("kb", kbJSON), ("out", outJSON)])
        let serialized = payload.toPrettyString()
        let reparsed = try parseJSON(serialized)
        #expect(reparsed["out"]?["value"] == .bool(true))

        let mermaid = try engine.formatMermaid()
        #expect(mermaid.hasPrefix("flowchart LR"))
        #expect(mermaid.contains("manages"))

        let dot = try engine.formatDot()
        #expect(dot.hasPrefix("digraph ThinkKB"))
        #expect(dot.contains("->"))

        let hover = engine.describeSymbolMarkdown("alice")
        #expect(hover?.contains("associate") == true)

        let brokenSrc = "role\nemployee\nemployee = not role\nbob <- role\nbob <- employee\n"
        let (_, diags) = LSP.analyzeSource(brokenSrc)
        #expect(diags.count == 1)
        #expect(diags[0].isContradiction)

        let midEditSrc = "person\nalice <- person\nmanages: A -> "
        let (partialEng, editDiags) = LSP.analyzeSource(midEditSrc)
        #expect(!editDiags.isEmpty)
        let completions = partialEng.completionItems()
        #expect(completions.contains(where: { $0.label == "alice" }))
    }

    @Test func allExampleScriptsRunCleanly() throws {
        let entries = try FileManager.default.contentsOfDirectory(atPath: "examples")
            .filter { $0.hasSuffix(".th") }
            .sorted()
        #expect(!entries.isEmpty)

        for entry in entries {
            let path = "examples/\(entry)"
            let src = try String(contentsOfFile: path, encoding: .utf8)
            let (_, outs) = try runScriptAt(src, path: path)
            #expect(!outs.isEmpty, "example \(path) produced no query output")
        }
    }
}
