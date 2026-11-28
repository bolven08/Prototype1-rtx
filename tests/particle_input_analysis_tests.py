import importlib.util
from pathlib import Path
import struct
import tempfile
import unittest

spec = importlib.util.spec_from_file_location("probe_analyzer", Path(__file__).resolve().parents[1] / "tools/analyze-particle-input.py")
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


class AnalysisTest(unittest.TestCase):
    def test_shader_input_color_not_confused_with_bgra_or_missing_data(self):
        with tempfile.TemporaryDirectory() as temp:
            directory = Path(temp)
            (directory / "particle_0001.vb").write_bytes(
                struct.pack("<3f4B2f", 1, 2, 3, 10, 20, 200, 0, .25, .5) +
                struct.pack("<3f4B2f", 4, 5, 6, 30, 40, 50, 128, .75, 1))
            (directory / "draws.txt").write_text(
                "DRAW frame=1 ps=A vs=B\n"
                " DECL stream=0 offset=0 type=2 usage=0 index=0\n"
                " DECL stream=0 offset=12 type=4 usage=10 index=0\n"
                " DECL stream=0 offset=16 type=1 usage=5 index=0\n"
                " GEOMETRY vb=0 ib=0 streamOffset=0 stride=24\n"
                " PARTICLE_INPUT status=saved file=particle_0001.vb offset=96 bytes=48 source=observed-write\n"
                "DRAW frame=2 ps=A vs=B\n PARTICLE_INPUT status=unavailable offset=0 bytes=48\n")
            result = module.analyze(directory)
            self.assertEqual(result["status_counts"], {"saved": 1, "unavailable": 1})
            draw = result["draws"][0]
            self.assertEqual(draw["vertices_in_range"], 2)
            self.assertEqual(draw["input_color_rgba8"]["max"], [200, 40, 30, 128])
            self.assertEqual(draw["input_color_rgba8"]["nonzero_rgb_zero_alpha"], 1)
            self.assertEqual(draw["usage5_index0"]["min"], [.25, .5])
            self.assertNotIn("input_color_rgba8", result["draws"][1])
            text = (directory / "draws.txt").read_text().replace("type=4 usage=10", "type=8 usage=10")
            (directory / "draws.txt").write_text(text)
            self.assertEqual(module.analyze(directory)["draws"][0]["input_color_rgba8"]["max"], [30, 40, 200, 128])
            (directory / "particle_0001.vb").write_bytes(b"short")
            with self.assertRaises(ValueError):
                module.analyze(directory)


if __name__ == "__main__":
    unittest.main()
