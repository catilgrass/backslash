"""Unit tests for the vanilla constant generator."""

from __future__ import annotations

import hashlib
import json
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

import gen_consts


class RenderTests(unittest.TestCase):
    def test_conditionals_cover_presence_and_changed_protocol_ids(self) -> None:
        versions = ["1.20.1", "1.20.2", "1.21", "1.21.1"]
        entries = {
            "1.20.1": {
                "minecraft:common": 5,
                "minecraft:speed": 1,
                "minecraft:legacy_only": 7,
            },
            "1.20.2": {"minecraft:common": 5, "minecraft:speed": 1},
            "1.21": {
                "minecraft:common": 5,
                "minecraft:speed": 0,
                "minecraft:new_item": 99,
            },
            "1.21.1": {
                "minecraft:common": 5,
                "minecraft:speed": 0,
                "minecraft:new_item": 99,
            },
        }
        text = gen_consts.render_module(
            "minecraft:item", "minecraft_items", versions, entries
        )
        self.assertTrue(text.startswith(gen_consts.MARKER))
        self.assertIn("// Module: std.minecraft_items", text)
        self.assertIn("//   1.20.1: 3 entries, protocol ids 1..7", text)
        self.assertIn(
            "export ITEMS_COMMON;\n"
            'const ITEMS_COMMON = "minecraft:common";\n'
            "export ITEMS_COMMON_ID;\n"
            "const ITEMS_COMMON_ID = 5;\n",
            text,
        )
        self.assertIn(
            "#if BACKEND_1_20_1 || BACKEND_1_20_2\n"
            "export ITEMS_SPEED;\n"
            'const ITEMS_SPEED = "minecraft:speed";\n'
            "export ITEMS_SPEED_ID;\n"
            "const ITEMS_SPEED_ID = 1;\n"
            "#elif BACKEND_1_21 || BACKEND_1_21_1\n"
            "export ITEMS_SPEED;\n"
            'const ITEMS_SPEED = "minecraft:speed";\n'
            "export ITEMS_SPEED_ID;\n"
            "const ITEMS_SPEED_ID = 0;\n"
            "#endif\n",
            text,
        )
        self.assertIn(
            "// minecraft:legacy_only; versions 1.20.1\n"
            "#if BACKEND_1_20_1\n"
            "export ITEMS_LEGACY_ONLY;\n"
            'const ITEMS_LEGACY_ONLY = "minecraft:legacy_only";\n'
            "export ITEMS_LEGACY_ONLY_ID;\n"
            "const ITEMS_LEGACY_ONLY_ID = 7;\n"
            "#endif\n",
            text,
        )
        self.assertIn(
            "// minecraft:new_item; versions 1.21-1.21.1\n"
            "#if BACKEND_1_21 || BACKEND_1_21_1\n"
            "export ITEMS_NEW_ITEM;\n"
            'const ITEMS_NEW_ITEM = "minecraft:new_item";\n'
            "export ITEMS_NEW_ITEM_ID;\n"
            "const ITEMS_NEW_ITEM_ID = 99;\n"
            "#endif\n",
            text,
        )

    def test_block_state_intervals_are_annotated(self) -> None:
        versions = ["1.20.1", "1.21.1"]
        entries = {
            "1.20.1": {"minecraft:oak_log": 10, "minecraft:stone": 1},
            "1.21.1": {"minecraft:oak_log": 12, "minecraft:stone": 1},
        }
        states = {
            "1.20.1": {
                "minecraft:oak_log": (130, 132),
                "minecraft:stone": (1, 1),
            },
            "1.21.1": {
                "minecraft:oak_log": (150, 152),
                "minecraft:stone": (1, 1),
            },
        }
        text = gen_consts.render_module(
            "minecraft:block", "minecraft_blocks", versions, entries, states
        )
        self.assertIn(
            "// minecraft:oak_log; versions 1.20.1-1.21.1; "
            "block states 1.20.1:130..132, 1.21.1:150..152",
            text,
        )
        self.assertIn(
            "// minecraft:stone; versions 1.20.1-1.21.1; block states 1..1", text
        )
        self.assertIn("state ids 1..132", text)

    def test_block_vocabulary_renders_sorted_version_tables(self) -> None:
        versions = ["1.20.1", "1.21"]
        registries = {
            "1.20.1": {
                "minecraft:block": {
                    "minecraft:stone": 1,
                    "minecraft:oak_log": 10,
                }
            },
            "1.21": {
                "minecraft:block": {
                    "minecraft:stone": 1,
                    "minecraft:heavy_core": 99,
                }
            },
        }
        text = gen_consts.render_block_vocabulary(versions, registries)
        self.assertTrue(text.startswith(gen_consts.MARKER))
        self.assertIn('"1.20.1" => Some(BLOCKS_1_20_1),', text)
        self.assertIn('"1.21" => Some(BLOCKS_1_21),', text)
        self.assertIn(
            "const BLOCKS_1_20_1: &[&str] = &[\n"
            '    "oak_log",\n'
            '    "stone",\n'
            "];\n",
            text,
        )
        self.assertIn(
            "const BLOCKS_1_21: &[&str] = &[\n"
            '    "heavy_core",\n'
            '    "stone",\n'
            "];\n",
            text,
        )
        self.assertNotIn("minecraft:stone", text.split("];", 1)[0])

    def test_identifiers_avoid_collisions_and_reserved_names(self) -> None:
        self.assertEqual(gen_consts.constant_prefix("minecraft_items"), "ITEMS_")
        self.assertEqual(gen_consts.constant_prefix("other_blocks"), "OTHER_BLOCKS_")
        identifiers = gen_consts.assign_identifiers(
            [
                "minecraft:a.b",
                "minecraft:a_b",
                "minecraft:1up",
                "minecraft:std",
                "minecraft:foo",
                "minecraft:foo_id",
                "other:thing",
            ]
        )
        all_names = set(identifiers.values()) | {
            f"{name}_ID" for name in identifiers.values()
        }
        self.assertEqual(len(all_names), 14)
        self.assertTrue(identifiers["minecraft:a_b"].startswith("A_B"))
        self.assertTrue(identifiers["minecraft:a.b"].startswith("A_B"))
        self.assertNotEqual(identifiers["minecraft:a.b"], identifiers["minecraft:a_b"])
        self.assertEqual(identifiers["minecraft:1up"], "N_1UP")
        self.assertEqual(identifiers["minecraft:std"], "N_STD")
        self.assertEqual(identifiers["minecraft:foo"], "FOO")
        self.assertNotEqual(identifiers["minecraft:foo_id"], "FOO_ID")
        self.assertTrue(identifiers["minecraft:foo_id"].startswith("FOO_ID_"))
        self.assertEqual(identifiers["other:thing"], "OTHER_THING")


class FileTests(unittest.TestCase):
    def test_write_modules_replaces_generated_files_and_keeps_manual_files(
        self,
    ) -> None:
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory)
            stale = output / "minecraft_old.bsl"
            stale.write_text(gen_consts.MARKER + "\nold\n", encoding="utf-8")
            manual = output / "minecraft_manual.bsl"
            manual.write_text("namespace std;\n", encoding="utf-8")
            written = gen_consts.write_modules(
                output,
                {"minecraft_items.bsl": gen_consts.MARKER + "\nnew\n"},
            )
            self.assertEqual([path.name for path in written], ["minecraft_items.bsl"])
            self.assertFalse(stale.exists())
            self.assertTrue(manual.exists())
            self.assertIn(
                "new", (output / "minecraft_items.bsl").read_text(encoding="utf-8")
            )
            again = gen_consts.write_modules(
                output,
                {"minecraft_items.bsl": gen_consts.MARKER + "\nnew\n"},
            )
            self.assertEqual(again, [])

    def test_eula_requires_signed_true(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            with self.assertRaises(gen_consts.GeneratorError):
                gen_consts.verify_eula(root)
            (root / "eula.txt").write_text("eula=false\n", encoding="utf-8")
            with self.assertRaises(gen_consts.GeneratorError):
                gen_consts.verify_eula(root)
            (root / "eula.txt").write_text("# comment\neula=true\n", encoding="utf-8")
            self.assertIn("eula=true", gen_consts.verify_eula(root))

    def test_offline_run_renders_from_cached_reports(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            root = work / "repo"
            cache = work / "cache"
            output = work / "stdlib"
            root.mkdir()
            (root / "eula.txt").write_text("eula=true\n", encoding="utf-8")
            config = work / "config.json"
            config.write_text(
                json.dumps(
                    {
                        "manifest_url": "unused",
                        "data_generator_main": "net.minecraft.data.Main",
                        "user_agent": "test",
                        "versions": {"1.20.1": 17},
                        "registry_modules": {
                            "minecraft:item": "minecraft_items",
                            "minecraft:block": "minecraft_blocks",
                        },
                    }
                ),
                encoding="utf-8",
            )
            version_dir = cache / "1.20.1"
            reports = version_dir / "generated" / "reports"
            reports.mkdir(parents=True)
            (cache / "version_manifest_v2.json").write_text(
                json.dumps({"versions": [{"id": "1.20.1", "url": "unused"}]}),
                encoding="utf-8",
            )
            server_jar = version_dir / "server.jar"
            server_jar.write_bytes(b"placeholder")
            digest = hashlib.sha1(b"placeholder").hexdigest()
            (version_dir / "mojang-version.json").write_text(
                json.dumps(
                    {"downloads": {"server": {"url": "unused", "sha1": digest}}}
                ),
                encoding="utf-8",
            )
            (reports / "registries.json").write_text(
                json.dumps(
                    {
                        "minecraft:item": {
                            "entries": {"minecraft:stone": {"protocol_id": 1}}
                        },
                        "minecraft:block": {
                            "entries": {"minecraft:stone": {"protocol_id": 1}}
                        },
                    }
                ),
                encoding="utf-8",
            )
            (reports / "blocks.json").write_text(
                json.dumps({"minecraft:stone": {"states": [{"id": 1}]}}),
                encoding="utf-8",
            )
            args = SimpleNamespace(
                root=str(root),
                output=str(output),
                block_vocabulary_output=str(work / "vanilla_blocks.rs"),
                block_vocabulary_version="1.20.1",
                cache=str(cache),
                config=str(config),
                java=None,
                offline=True,
                force=False,
            )
            with mock.patch.object(
                gen_consts, "resolve_java", return_value=("java", 17)
            ):
                self.assertEqual(gen_consts.run(args), 0)
            items = (output / "minecraft_items.bsl").read_text(encoding="utf-8")
            self.assertIn(
                "export ITEMS_STONE;\n"
                'const ITEMS_STONE = "minecraft:stone";\n'
                "export ITEMS_STONE_ID;\n"
                "const ITEMS_STONE_ID = 1;",
                items,
            )
            blocks = (output / "minecraft_blocks.bsl").read_text(encoding="utf-8")
            self.assertIn("block states 1..1", blocks)
            vocabulary = (work / "vanilla_blocks.rs").read_text(encoding="utf-8")
            self.assertIn('"1.20.1" => Some(BLOCKS_1_20_1),', vocabulary)
            self.assertIn(
                'const BLOCKS_1_20_1: &[&str] = &[\n    "stone",\n];\n',
                vocabulary,
            )
            self.assertEqual(
                (version_dir / "eula.txt").read_text(encoding="utf-8"),
                "eula=true\n",
            )

    def test_load_config_keeps_version_order_and_validates(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "config.json"
            path.write_text(
                json.dumps(
                    {
                        "manifest_url": "https://example.invalid/manifest.json",
                        "data_generator_main": "net.minecraft.data.Main",
                        "user_agent": "test",
                        "versions": {"1.20.1": 17, "1.21.1": 21},
                        "registry_modules": {"minecraft:item": "minecraft_items"},
                    }
                ),
                encoding="utf-8",
            )
            config = gen_consts.load_config(path)
            self.assertEqual(
                [(target.version, target.min_java) for target in config.targets],
                [("1.20.1", 17), ("1.21.1", 21)],
            )
            self.assertEqual(
                config.registry_modules, (("minecraft:item", "minecraft_items"),)
            )
            path.write_text(
                json.dumps(
                    {
                        "manifest_url": "unused",
                        "data_generator_main": "net.minecraft.data.Main",
                        "user_agent": "test",
                        "versions": {"1.20.1": 17},
                        "registry_modules": {"minecraft:item": "BadStem"},
                    }
                ),
                encoding="utf-8",
            )
            with self.assertRaises(gen_consts.GeneratorError):
                gen_consts.load_config(path)


if __name__ == "__main__":
    unittest.main()
