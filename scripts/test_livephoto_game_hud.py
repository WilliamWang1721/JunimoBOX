#!/usr/bin/env python3
"""Compile and exercise shipping only .NET Live Photo HUD helpers offline."""
from pathlib import Path
import re
import shutil
import subprocess
import tempfile


def main():
    root = Path(__file__).resolve().parents[1]
    source = root / "companion_mod"
    entry = (source / "ModEntry.cs").read_text(encoding="utf-8")
    hud = entry[entry.index("    internal sealed class LivePhotoSavedTokens"):
                entry.index("    internal sealed class LivePhotoAckDto")]
    with tempfile.TemporaryDirectory(prefix="junimobox-livephoto-hud-") as folder:
        out = Path(folder)
        (out / "GameHud.cs").write_text(
            "using System;\nusing System.Collections.Generic;\nnamespace JunimoBox.Companion {\n"
            + hud + "}\n",
            encoding="utf-8",
        )
        shutil.copy(root / "tests/livephoto_game_hud/Program.cs", out)
        # Invoke the SDK's C# compiler directly. This fixture needs no packages
        # or NuGet first-run state, and never writes a distributable Companion.
        sdks = subprocess.check_output(["dotnet", "--list-sdks"], text=True)
        installed = re.findall(r"^(8\.\S+) \[(.+)\]$", sdks, re.MULTILINE)
        if not installed:
            raise SystemExit("The .NET 8 SDK is required for this offline fixture.")
        version, folder = installed[-1]
        sdk = Path(folder)
        compiler = sdk / version / "Roslyn/bincore/csc.dll"
        packs = sdk.parent / "packs/Microsoft.NETCore.App.Ref"
        references = sorted(packs.glob("8.*/ref/net8.0"))
        if not references:
            raise SystemExit("Missing .NET 8 reference assemblies.")
        args = ["-nologo", "-langversion:10", "-nullable:enable", "-warnaserror+", "-target:exe", "-out:Fixture.dll"]
        args.extend(f'-r:"{p}"' for p in sorted(references[-1].glob("*.dll")))
        args.extend(p.name for p in sorted(out.glob("*.cs")))
        (out / "fixture.rsp").write_text("\n".join(args), encoding="utf-8")
        subprocess.run(["dotnet", str(compiler), "@fixture.rsp"], cwd=out, check=True)
        (out / "Fixture.runtimeconfig.json").write_text(
            '{"runtimeOptions":{"tfm":"net8.0","framework":{"name":"Microsoft.NETCore.App","version":"8.0.0"}}}',
            encoding="utf-8")
        subprocess.run(["dotnet", "Fixture.dll"], cwd=out, check=True)


if __name__ == "__main__":
    main()
