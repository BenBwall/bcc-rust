"""Tests for the malformed-input sweep's mutators, classifier and reducer.

Run from the repository root with
`python -m unittest discover -s scripts -p "test_malformed_input_sweep.py"`.
"""

from pathlib import Path
import random
import tempfile
import unittest

import malformed_input_sweep as sweep

SOURCE = """#include <stdio.h>
#define TWICE(x) ((x) + (x))
/* a comment */
struct point { int x, y; };
int main(void) {
    struct point p = { 1, 2 };
    const char *s = "text\\n";
    return TWICE(p.x) + s[0] - 'a';  // done
}
"""


class CorpusFixture:
    def __init__(self):
        self.directory = tempfile.TemporaryDirectory()
        root = Path(self.directory.name)
        for name, text in (("repo__a.c", SOURCE), ("gen__b.c", "int f(void) { return 1; }\n"),
                           ("gccdg__c.c", "void g(int *p) { *p = 0; }\n")):
            (root / name).write_text(text)
        self.files = sweep.corpus_files(root)

    def close(self):
        self.directory.cleanup()


class LexerTests(unittest.TestCase):
    def test_tokens_join_back_to_the_source(self):
        for text in (SOURCE, "a\\\nb", "\"unterminated", "/* open", "'\\''", "@`$\x7f",
                     "xéy \\u0041 ??= %:%: <::>"):
            self.assertEqual(sweep.join(sweep.lex(text)), text)

    def test_kinds(self):
        kinds = {text: kind for kind, text in sweep.lex(SOURCE)}
        self.assertEqual(kinds["struct"], "ident")
        self.assertEqual(kinds["\"text\\n\""], "string")
        self.assertEqual(kinds["'a'"], "char")
        self.assertEqual(kinds["/* a comment */"], "comment")
        self.assertEqual(kinds["->"] if "->" in kinds else "punct", "punct")
        self.assertEqual(kinds["1"], "number")


class MutatorTests(unittest.TestCase):
    def setUp(self):
        self.corpus = CorpusFixture()
        self.builtins = ["__builtin_trap", "__builtin_object_size"]

    def tearDown(self):
        self.corpus.close()

    def test_a_seed_always_gives_the_same_input(self):
        for seed in (1, 2, 77, 4242):
            first = sweep.make_case(seed, self.corpus.files, self.builtins)
            second = sweep.make_case(seed, self.corpus.files, self.builtins)
            self.assertEqual(first.data, second.data)
            self.assertEqual(first.mutations, second.mutations)
            self.assertEqual(first.options, second.options)

    def test_every_family_occurs(self):
        families = set()
        for seed in range(1, 400):
            case = sweep.make_case(seed, self.corpus.files, self.builtins)
            families.update(m.split(":")[0] for m in case.mutations)
        for family in ("base", "token", "byte", "pp", "splice", "truncate", "targeted",
                       "nesting", "driver"):
            self.assertIn(family, families)

    def test_token_mutations_change_the_source(self):
        for kind in sweep.TOKEN_KINDS:
            changed = sum(sweep.mutate_tokens(random.Random(seed), SOURCE, kind) != SOURCE
                          for seed in range(20))
            self.assertGreater(changed, 10, kind)

    def test_byte_mutations_change_the_bytes(self):
        data = SOURCE.encode()
        for kind in sweep.BYTE_KINDS:
            self.assertNotEqual(sweep.mutate_bytes(random.Random(3), data, kind), data, kind)

    def test_preprocessor_mutations_change_the_source(self):
        for kind in sweep.PP_KINDS:
            self.assertNotEqual(sweep.mutate_preprocessor(random.Random(5), SOURCE, kind),
                                SOURCE, kind)

    def test_truncation_shortens(self):
        for seed in range(30):
            self.assertLess(len(sweep.truncate(random.Random(seed), SOURCE)), len(SOURCE))

    def test_every_targeted_kind_generates_a_main(self):
        for kind in sweep.TARGETED:
            for seed in range(10):
                source = sweep.targeted(random.Random(seed), kind, self.builtins)
                self.assertIn("main", source, kind)

    def test_nesting_straddles_the_limit(self):
        depths = set()
        for seed in range(200):
            source, options, name = sweep.nesting(random.Random(seed))
            if name == "parens" and options:
                limit = int(options[0].split("=")[1])
                depths.add(source.count("(") - 1 - limit)  # less `main(void)`
        self.assertTrue(any(d < 0 for d in depths) and any(d > 0 for d in depths))

    def test_driver_options_with_a_response_file(self):
        seen = False
        for seed in range(50):
            options, response = sweep.driver_options(random.Random(seed), "--gcc-mode", "a.rsp")
            self.assertTrue(options)
            seen |= response is not None
        self.assertTrue(seen)

    def test_builtin_names_come_from_the_registry(self):
        names = sweep.builtin_names()
        self.assertGreater(len(names), 1000)
        self.assertIn("__builtin_object_size", names)


class ClassifierTests(unittest.TestCase):
    def outcome(self, status=1, stderr="", rss_kb=1000, timed_out=False):
        return sweep.Outcome(status, stderr, 0.1, rss_kb, timed_out)

    def test_findings(self):
        cap = 1 << 20
        self.assertIsNone(sweep.finding_kind(self.outcome(stderr="error: x"), cap))
        self.assertEqual(sweep.finding_kind(self.outcome(timed_out=True), cap), "timeout")
        self.assertEqual(sweep.finding_kind(self.outcome(rss_kb=cap + 1), cap), "memory")
        self.assertEqual(sweep.finding_kind(self.outcome(status=-11), cap), "signal")
        panic = "thread 'main' panicked at src/a.rs:10:5:\nindex out of bounds"
        self.assertEqual(sweep.finding_kind(self.outcome(status=101, stderr=panic), cap),
                         "panic")
        self.assertEqual(sweep.finding_key("panic", self.outcome(stderr=panic), "sema"),
                         "panic src/a.rs:10")
        internal = "error: internal error: value 12 is missing a semantic fact"
        self.assertEqual(sweep.finding_key("crash", self.outcome(stderr=internal), "ir"),
                         "crash error: internal error: value N is missing a semantic fact")

    def test_diagnostics_in_both_formats(self):
        stderr = ("error: expected `;`\n --> input.c:3:4\n  |\n"
                  "input.c:5:1: warning: unused [-Wunused]\n"
                  "error: no place\n")
        self.assertEqual(sweep.diagnostics(stderr), [
            ("error", "expected `;`", "input.c", 3, 4),
            ("warning", "unused [-Wunused]", "input.c", 5, 1),
            ("error", "no place", None, None, None)])

    def test_quality_problems(self):
        apart = "error: a\n --> input.c:1:1\nerror: a\n --> input.c:1:5\n"
        self.assertEqual(sweep.diagnostic_quality(apart, "input.c", 3), [])
        twice = "error: a\n --> input.c:1:1\nerror: a\n --> input.c:1:1\n"
        self.assertEqual([p[0] for p in sweep.diagnostic_quality(twice, "input.c", 3)],
                         ["duplicate"])
        outside = "error: a\n --> input.c:9:1\n"
        self.assertEqual([p[0] for p in sweep.diagnostic_quality(outside, "input.c", 3)],
                         ["outside-input"])
        self.assertEqual(sweep.diagnostic_quality(outside, "input.c", None), [])
        cascade = "".join(f"error: e{i}\n --> input.c:1:{i}\n" for i in range(60))
        self.assertEqual([p[0] for p in sweep.diagnostic_quality(cascade, "input.c", 3)],
                         ["cascade"])


class ReducerTests(unittest.TestCase):
    def test_ddmin_finds_a_minimal_subsequence(self):
        items = list(range(40))
        found = sweep.ddmin(items, lambda xs: 7 in xs and 31 in xs)
        self.assertEqual(found, [7, 31])

    def test_reduce_input_keeps_the_trigger(self):
        data = SOURCE.encode()
        reduced = sweep.reduce_input(data, lambda d: b"TWICE" in d and b"'a'" in d)
        self.assertLessEqual(len(reduced), len("TWICE'a'"))
        self.assertIn(b"TWICE", reduced)


if __name__ == "__main__":
    unittest.main()
