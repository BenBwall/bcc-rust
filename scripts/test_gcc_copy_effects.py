"""Tests for gcc_copy_effects.py's readers of GCC's and bcc's assembly."""

import unittest

import gcc_copy_effects as effects


class ReaderTests(unittest.TestCase):
    def test_layout_values_read_gcc_and_bcc_forms(self):
        gcc = "R0:\n\t.long\t64\nR1:\n\t.zero\t4\n"
        bcc = "R0:\n\t.byte\t64,0,0,0\nR1:\n\t.zero\t4\n"
        self.assertEqual(effects.layout_values(gcc, 2), [64, 0])
        self.assertEqual(effects.layout_values(bcc, 2), [64, 0])
        self.assertIsNone(effects.layout_values(gcc, 3))

    def test_symbol_facts_read_the_copies_only(self):
        assembly = "\n".join([
            '\t.section\t.xs,"ax",@progbits', "\t.globl\tsrc", "src:", "\t.p2align\t6", "\t.globl\tdst",
            "dst:", '\t.section\t.init_array.00200,"aw"', "\t.quad\tdst", "\t.quad\tsrc", "\t.comm\tmid,4,32",
        ])
        self.assertEqual(effects.symbol_facts(assembly), [
            "mid COMMON LOCAL DEFAULT align32=1", "dst .xs GLOBAL DEFAULT align32=1", "array .init_array.200:dst"])

    def test_a_local_common_symbol_is_an_object_in_bss(self):
        assembly = "\t.local\tdst\n\t.comm\tdst,4,32\n"
        self.assertEqual(effects.symbol_facts(assembly), ["dst .bss LOCAL DEFAULT align32=1"])

    def test_tls_row_names_the_relocation(self):
        self.assertEqual(effects.tls_row("\tmovq\tdst@gottpoff(%rip), %rax\n"), ["tls dst gottpoff"])
        self.assertEqual(effects.tls_row("\tleaq\tdst@TPOFF(%rax), %rax\n"), ["tls dst tpoff"])
        self.assertEqual(effects.tls_row("\tcall\tdst@PLT\n"), [])

    def test_code_variants_move_the_attribute_to_the_copy_s_line(self):
        source = "int src(int);\nint dst(int) [[gnu::copy(src)]];\nint caller(int a);\n"
        self.assertEqual(effects.code_variant(source, "[[gnu::copy(src)]]", ""),
                         "int src(int);\nint dst(int) ;\nint caller(int a);\n")
        self.assertEqual(effects.code_variant(source, "[[gnu::copy(src)]]", "_Noreturn"),
                         "int src(int);\n_Noreturn int dst(int) ;\nint caller(int a);\n")

    def test_code_facts_read_calls_the_store_and_the_section(self):
        gcc = "\n".join(["\t.text", "caller:", "\tcall\tdst", "\tmovl\t%eax, sink(%rip)", "\tjmp\tdst",
                         "\t.size\tcaller, .-caller", '\t.section\t.text.unlikely,"ax",@progbits', "dst:"])
        bcc = "\n".join(["caller:", "\tcallq\tdst@PLT", "\tretq", "\t.size\tcaller, .-caller"])
        self.assertEqual(effects.code_facts(gcc), "calls=2 sink=1 section=.text.unlikely")
        self.assertEqual(effects.code_facts(bcc), "calls=1 sink=0")

    def test_attribute_facts_read_warnings_returns_and_calls(self):
        assembly = "\n".join(["n:", "\tmovl\t$7, %eax", "\tret", "\t.size\tn, .-n", "f:", "\tcall\tcl",
                               "\tcallq\tcl@PLT", "\t.size\tf, .-f", "dst.cold:", "\tcall\t__ubsan_handle_nonnull_return_v1"])
        self.assertEqual(effects.attribute_facts(assembly, "x.c:1: warning: too many\n", "warnings"), "warnings=1")
        self.assertEqual(effects.attribute_facts(assembly, "", "returns:n"), "returns=7")
        self.assertEqual(effects.attribute_facts(assembly, "", "calls:cl:f"), "calls=2")
        self.assertEqual(effects.attribute_facts(assembly, "", "calls:nonnull_return:*"), "calls=1")

    def test_every_case_has_an_expectation(self):
        text = effects.FIXTURE.read_text()
        for block in text.split("=== ")[1:]:
            name, rest = block.split("\n", 1)
            source, expected = rest.split("--- gcc\n")
            self.assertTrue(expected.strip(), name)
            if not name.startswith("pointer."):
                self.assertRegex(source, r"copy(__)?\(", name)

    def test_the_type_table_is_the_kept_cases_classes(self):
        self.assertEqual(effects.TYPE_TABLE.read_text(), effects.render_types(effects.FIXTURE.read_text()))

    def test_level_rows_read_the_probes(self):
        text = ("=== level.object.pointee.tag\nx\n--- gcc\nvalues 1\n"
                "=== level.object.element.tag\nx\n--- gcc\nvalues 8\n"
                "=== level.object.element.pointer\nx\n--- gcc\nvalues 8\n"
                "=== attribute.format_typedef\nx\n--- gcc\ncopy c\nverdict written\n")
        self.assertEqual(effects.level_rows(text), [
            ("Function", "Direct", True), ("Object", "Element", False), ("Object", "Pointee", True)])

    def test_type_rows_come_from_named_and_addressed_sources_only(self):
        names = ["layout.ptr_tag_al16.deref.member", "layout.ptr_tag_al16.name.member",
                 "layout.tag_packed.name.bitfield", "position.vector.gnu_pointer", "shape.al.gnu_before"]
        self.assertEqual(effects.type_rows(names), [
            ("aligned", "struct*", "Member"), ("packed", "struct", "BitField"),
            ("vector_size", "typedef", "Type")])


if __name__ == "__main__":
    unittest.main()
