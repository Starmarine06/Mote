"""Draws the package logos from the same artwork as the .exe icon."""
import os
import runpy

here = os.path.dirname(os.path.abspath(__file__))
os.chdir(os.path.join(here, "..", "res"))
draw = runpy.run_path("make_icon.py")["draw"]
out = os.path.join(here, "Assets")
os.makedirs(out, exist_ok=True)
for name, size in [("StoreLogo", 50), ("Square44x44Logo", 44), ("Square150x150Logo", 150), ("StoreListing300", 300)]:
    draw(size).save(os.path.join(out, name + ".png"))
draw(44).save(os.path.join(out, "Square44x44Logo.targetsize-44_altform-unplated.png"))
