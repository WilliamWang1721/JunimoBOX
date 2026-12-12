"""Regression tests for whole-source and diff-aware UI string extraction."""

from pathlib import Path
import subprocess
import tempfile
import unittest

import audit_i18n as audit


class UiExtractionTests(unittest.TestCase):
    def test_equivalent_single_line_and_multiline_calls(self):
        sources = (
            'let heading = crate::i18n::tr("设置", "設定", "Settings");',
            'let heading = crate::i18n::tr(\n    "设置",\n    "設定",\n    "Settings",\n);',
        )
        for number, source in enumerate(sources):
            with self.subTest(number=number):
                [literal] = audit.ui_literals(audit.source_tokens(source))
                self.assertEqual(("tr", "设置"), (literal.kind, literal.key))
                bounds = audit.newlines(source)
                self.assertTrue(audit.intersects({1 + number},
                    audit.line_at(bounds, literal.start), audit.line_at(bounds, literal.end - 1)))

    def test_lexical_boundaries_and_raw_strings(self):
        source = r'''
            // tr("注释", "Ignored");
            /* outside /* tr("嵌套", "Ignored"); */ tr("注释", "Ignored"); */
            let expression = r##"tr("代码示例", "Example")"##;
            let delimiter = '"';
            ui.label(i18n::localize_str(r#"帮助 https://example.org/"#));
            ui.selectable_value(&mut selected, "id".into(), "原始标签");
            pixel_checkbox(ui, &mut selected, if busy { "暂停" } else { "继续" });
        '''
        self.assertEqual(
            [("localize", "帮助 https://example.org/"), ("raw", "原始标签"),
             ("pixel", "暂停"), ("pixel", "继续")],
            [(match.kind, match.key) for match in audit.ui_literals(audit.source_tokens(source))],
        )


class DiffGateTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.git("init", "-q")
        self.git("config", "user.name", "Test")
        self.git("config", "user.email", "test@example.invalid")
        (self.root / "src").mkdir()
        functions = ["lookup_en_exact", *audit.REGIONAL.values()]
        (self.root / "src/i18n.rs").write_text(
            "".join(f"fn {name}() {{\n}}\n" for name in functions), encoding="utf-8"
        )
        self.source = self.root / "src/app.rs"

    def git(self, *args):
        return subprocess.run(
            ["git", *args], cwd=self.root, check=True, capture_output=True, text=True,
        ).stdout.strip()

    def commit(self):
        self.git("add", ".")
        self.git("commit", "-qm", "fixture")

    def test_moved_localized_key_is_exempt_but_legacy_literal_is_not(self):
        self.source.write_text(
            'old_ui!("原先没有翻译");\nlet old_label = localize_str(\n    "已翻译的移动项",\n);\n',
            encoding="utf-8",
        )
        self.commit()
        self.source.write_text(
            'let label = i18n::tr(\n "新字符串", "新字串", "New text",\n);\n'
            'let label = localize_str("原先没有翻译");\n'
            'let moved = localize_str("已翻译的移动项");\n',
            encoding="utf-8",
        )
        base, target = audit.comparison_revisions(self.root, "HEAD")
        errors, count = audit.diff_gate(self.root, base, target, {"en": set(), "fr": set()})
        self.assertEqual(2, count)
        self.assertEqual(2, len(errors))
        self.assertIn("new UI string '新字符串'", errors[0])
        self.assertIn("existing literal newly localized UI string '原先没有翻译'", errors[1])

    def test_explicit_range_reads_the_target_even_when_worktree_differs(self):
        self.source.write_text('let x = "neutral";\n', encoding="utf-8")
        self.commit()
        self.source.write_text('let x = localize_str("历史目标");\n', encoding="utf-8")
        self.commit()
        self.source.write_text('let x = localize_str("工作区");\n', encoding="utf-8")
        base, target = audit.comparison_revisions(self.root, "HEAD~1..HEAD")
        errors, _ = audit.diff_gate(self.root, base, target, {"en": set()})
        self.assertEqual(1, len(errors))
        self.assertIn("历史目标", errors[0])
        self.assertNotIn("工作区", errors[0])

    def test_three_dot_range_uses_git_merge_base(self):
        self.source.write_text('let x = "common";\n', encoding="utf-8")
        self.commit()
        common = self.git("rev-parse", "HEAD")
        self.git("branch", "topic")
        self.source.write_text('let x = localize_str("基线分支");\n', encoding="utf-8")
        self.commit()
        left = self.git("rev-parse", "HEAD")
        self.git("checkout", "-q", "topic")
        self.source.write_text('let x = localize_str("目标分支");\n', encoding="utf-8")
        self.commit()
        right = self.git("rev-parse", "HEAD")
        self.assertEqual((common, right), audit.comparison_revisions(self.root, f"{left}...{right}"))


if __name__ == "__main__":
    unittest.main()
