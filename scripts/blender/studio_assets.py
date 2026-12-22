"""LiveSetup — génération headless des assets du thème « 3D Studio » avec Blender.

    blender --background --factory-startup --python scripts/blender/studio_assets.py -- [options]

Options (après « -- ») :
    --out DIR       dossier du thème (défaut : templates/overlays/studio du dépôt)
    --renders DIR   passes pré-rendues (défaut : scripts/blender/out)
    --png           rend l'emblème en PNG RGBA 1920×1080 et 1080×1920 (fond transparent)
    --webm          rend une boucle de 4 s à 60 i/s en WebM VP9 avec alpha (1080×1080)
    --samples N     échantillons Eevee pour les passes (défaut 64)

Ce que produit le script :
    <out>/studio-assets.js   module ES : { version, blender, meshes, glb } — .glb en base64,
                             lu par studio-scene.js (GLTFLoader). Remplace le fichier vide livré.
    <renders>/studio.glb     copie binaire du .glb (inspection dans Blender / three.js editor)
    <renders>/…              passes optionnelles, utilisables en source Média OBS (alpha VP9)

Géométrie (unités = unités de la scène three.js, mêmes proportions que le repli procédural) :
    LS_Ring_A       anneau extérieur usiné : profil arrondi + 24 encoches sur la tranche
    LS_Ring_B       anneau intérieur anodisé, profil arrondi
    LS_Ring_C       orbite fine (tore 2,62 / 0,007)
    LS_Emblem       gemme icosaédrique aux arêtes chanfreinées (facettes nettes)
    LS_Frame_16x9   biseau du cadre webcam pour une source 16:9 (16 × 9 unités) ; utilisé
                    tel quel si la source est en 16:9, sinon le cadre procédural prend le relais
    + caméra (35°, z = 9) et lumières key / rim (référence ; le rendu temps réel les recrée
      pour suivre les couleurs de marque en direct).

Repère : les pièces sont modélisées dans le plan XZ de Blender, face à -Y (vue de face) ;
l'export glTF (+Y en haut) les place dans le plan XY de three.js, face à +Z (la caméra).

Compatibilité : écrit pour Blender 3.6 LTS → 4.x (API bmesh / glTF stables). Les noms qui
ont changé entre versions (moteur Eevee, entrées du Principled BSDF, options d'export) sont
résolus à l'exécution. VERIFY(Blender) : lancer une fois avec la version installée et
contrôler la sortie « OK » ; GLTFLoader nomme chaque Mesh comme son nœud (nom d'objet).
"""

import argparse
import base64
import math
import os
import sys

import bmesh
import bpy

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.normpath(os.path.join(HERE, "..", ".."))

# Proportions partagées avec templates/overlays/studio/studio-scene.js (repli procédural).
RING_A = dict(outer=2.2, inner=1.94, depth=0.16, bevel=0.05, notches=24, notch_depth=0.035)
RING_B = dict(outer=1.72, inner=1.56, depth=0.12, bevel=0.04)
RING_C = dict(radius=2.62, tube=0.007)
EMBLEM = dict(radius=0.78, chamfer=0.035)
FRAME = dict(w=16.0, h=9.0, thick=0.045 * 9.0, radius=0.075 * 9.0)


def parse_args():
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    p = argparse.ArgumentParser(prog="studio_assets.py")
    p.add_argument("--out", default=os.path.join(REPO, "templates", "overlays", "studio"))
    p.add_argument("--renders", default=os.path.join(HERE, "out"))
    p.add_argument("--png", action="store_true")
    p.add_argument("--webm", action="store_true")
    p.add_argument("--samples", type=int, default=64)
    return p.parse_args(argv)


# ── Construction : balayage d'un profil le long d'un chemin fermé ──────────────
def rounded_profile(hw, hd, r, seg=6):
    """Section rectangulaire arrondie (u = vers l'extérieur, v = vers la caméra)."""
    r = min(r, hw, hd)
    pts = []
    for su, sv, a0 in ((1, 1, 0), (-1, 1, 90), (-1, -1, 180), (1, -1, 270)):
        for s in range(seg + 1):
            a = math.radians(a0 + 90 * s / seg)
            pts.append((su * (hw - r) + r * math.cos(a), sv * (hd - r) + r * math.sin(a)))
    return pts


def circle_path(radius, steps):
    out = []
    for i in range(steps):
        a = 2 * math.pi * i / steps
        out.append((radius * math.cos(a), radius * math.sin(a), math.cos(a), math.sin(a)))
    return out


def rounded_rect_path(w, h, r, seg=12):
    """Ligne médiane d'un rectangle arrondi, avec la normale sortante à chaque point."""
    pts = []
    cx, cz = w / 2 - r, h / 2 - r
    for sx, sz, a0 in ((1, 1, 0), (-1, 1, 90), (-1, -1, 180), (1, -1, 270)):
        for s in range(seg + 1):
            a = math.radians(a0 + 90 * s / seg)
            pts.append((sx * cx + r * math.cos(a), sz * cz + r * math.sin(a), math.cos(a), math.sin(a)))
    return pts


def sweep(name, path, profile, offset=None, smooth=True):
    """Maille fermée : `profile` (u, v) balayé le long de `path` (x, z, nx, nz) dans le plan XZ.
    `offset(i, u)` retire de la matière vers l'intérieur (encoches)."""
    bm = bmesh.new()
    loops = []
    n = len(path)
    for i, (x, z, nx, nz) in enumerate(path):
        loop = []
        for u, v in profile:
            uu = u - (offset(i, u) if offset else 0.0)
            loop.append(bm.verts.new((x + nx * uu, -v, z + nz * uu)))
        loops.append(loop)
    m = len(profile)
    for i in range(n):
        a, b = loops[i], loops[(i + 1) % n]
        for j in range(m):
            k = (j + 1) % m
            bm.faces.new((a[j], b[j], b[k], a[k]))
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-6)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    for poly in me.polygons:
        poly.use_smooth = smooth
    obj = bpy.data.objects.new(name, me)
    bpy.context.scene.collection.objects.link(obj)
    return obj


def ring(name, outer, inner, depth, bevel, notches=0, notch_depth=0.0, steps=None):
    rc, hw, hd = (outer + inner) / 2, (outer - inner) / 2, depth / 2 + bevel
    steps = steps or (notches * 15 if notches else 192)
    offset = None
    if notches:
        def offset(i, u):
            frac = (i * notches / steps) % 1.0
            if frac >= 0.3 or u <= hw * 0.35:
                return 0.0
            return notch_depth * math.sin(math.pi * frac / 0.3) ** 2 * (u / hw)
    return sweep(name, circle_path(rc, steps), rounded_profile(hw, hd, bevel * 1.6), offset)


def torus(name, radius, tube):
    prof = [(tube * math.cos(2 * math.pi * k / 8), tube * math.sin(2 * math.pi * k / 8)) for k in range(8)]
    return sweep(name, circle_path(radius, 256), prof)


def emblem(name, radius, chamfer):
    bm = bmesh.new()
    try:
        bmesh.ops.create_icosphere(bm, subdivisions=1, radius=radius)
    except TypeError:  # Blender < 3.0
        bmesh.ops.create_icosphere(bm, subdivisions=1, diameter=radius)
    try:
        bmesh.ops.bevel(bm, geom=list(bm.edges), offset=chamfer, segments=1, profile=0.5, affect="EDGES")
    except TypeError:
        bmesh.ops.bevel(bm, geom=list(bm.edges), offset=chamfer, segments=1, profile=0.5, vertex_only=False)
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    obj = bpy.data.objects.new(name, me)  # facettes : ombrage plat
    bpy.context.scene.collection.objects.link(obj)
    return obj


def frame(name, w, h, thick, radius):
    bevel = thick * 0.34
    hd = (thick * 0.5 + 2 * bevel) / 2
    path = rounded_rect_path(w - thick, h - thick, max(0.01, radius - thick / 2))
    return sweep(name, path, rounded_profile(thick / 2, hd, bevel))


# ── Matériaux (rendus Blender ; en direct, three.js applique les couleurs de marque) ──
def set_input(node, names, value):
    for n in names:
        if n in node.inputs:
            node.inputs[n].default_value = value
            return


def material(name, color, metallic, roughness, coat=0.0, emission=0.0):
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    bsdf = next(n for n in mat.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    set_input(bsdf, ["Base Color"], (*color, 1.0))
    set_input(bsdf, ["Metallic"], metallic)
    set_input(bsdf, ["Roughness"], roughness)
    set_input(bsdf, ["Coat Weight", "Clearcoat"], coat)
    if emission:
        set_input(bsdf, ["Emission Color", "Emission"], (*color, 1.0))
        set_input(bsdf, ["Emission Strength"], emission)
    return mat


def srgb(hexstr):
    def lin(c):
        c /= 255.0
        return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4
    return tuple(lin(int(hexstr[i:i + 2], 16)) for i in (1, 3, 5))


def build_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    accent, accent2 = srgb("#4F7CFF"), srgb("#FF9F43")
    chrome = material("LS_Chrome", srgb("#1B1E27"), 1.0, 0.26, coat=1.0)
    anodized = material("LS_Anodized", accent, 0.75, 0.32, coat=0.8)
    gem = material("LS_Gem", accent, 0.9, 0.14, coat=1.0)
    line = material("LS_Line", accent2, 0.0, 0.5, emission=4.0)

    parts = [
        (ring("LS_Ring_A", **RING_A), chrome),
        (ring("LS_Ring_B", **RING_B), anodized),
        (torus("LS_Ring_C", **RING_C), line),
        (emblem("LS_Emblem", **EMBLEM), gem),
        (frame("LS_Frame_16x9", **FRAME), chrome),
    ]
    for obj, mat in parts:
        obj.data.materials.append(mat)
    # Le cadre ne fait pas partie de l'emblème : écarté des passes pré-rendues.
    frame_obj = parts[-1][0]

    cam_data = bpy.data.cameras.new("LS_Camera")
    cam_data.sensor_fit = "VERTICAL"
    cam_data.angle_y = math.radians(35)
    cam = bpy.data.objects.new("LS_Camera", cam_data)
    cam.location = (0, -9, 0)
    cam.rotation_euler = (math.radians(90), 0, 0)
    scene.collection.objects.link(cam)
    scene.camera = cam

    def light(name, kind, energy, color, loc):
        data = bpy.data.lights.new(name, kind)
        data.energy = energy
        data.color = color
        obj = bpy.data.objects.new(name, data)
        obj.location = loc
        scene.collection.objects.link(obj)
        direction = -obj.location.normalized()
        obj.rotation_euler = direction.to_track_quat("-Z", "Y").to_euler()
        return obj

    light("LS_Key", "SUN", 3.0, (1, 1, 1), (-3, -6, 4))
    light("LS_Rim_A", "POINT", 900.0, accent, (-5, 4, 2))
    light("LS_Rim_B", "POINT", 900.0, accent2, (5, 4, -1.5))

    world = bpy.data.worlds.new("LS_World")
    world.use_nodes = True
    bg = world.node_tree.nodes.get("Background")
    if bg:
        bg.inputs[0].default_value = (0.02, 0.022, 0.03, 1)
        bg.inputs[1].default_value = 1.0
    scene.world = world
    return scene, [p[0] for p in parts], frame_obj


# ── Export ─────────────────────────────────────────────────────────────────────
def export_glb(path):
    opts = dict(filepath=path, export_format="GLB", use_selection=False, export_apply=True, export_yup=True,
                export_cameras=True, export_lights=True, export_animations=False,
                export_draco_mesh_compression_enable=False)
    optional = ["export_draco_mesh_compression_enable", "export_animations", "export_lights", "export_cameras"]
    while True:
        try:
            bpy.ops.export_scene.gltf(**opts)
            return
        except TypeError as e:  # option inconnue dans cette version de Blender
            if not optional:
                raise
            dropped = optional.pop(0)
            opts.pop(dropped, None)
            print(f"[LiveSetup] export glTF : option « {dropped} » ignorée ({e})")


def write_module(out_dir, glb_bytes, meshes):
    version = ".".join(str(v) for v in bpy.app.version)
    b64 = base64.b64encode(glb_bytes).decode("ascii")
    names = ", ".join(f'"{m}"' for m in meshes)
    js = (
        "// LiveSetup — assets Blender du thème « 3D Studio ».\n"
        f"// Généré par scripts/blender/studio_assets.py (Blender {version}) : ne pas modifier à la main.\n"
        "// Remettre `export default null;` pour revenir au rendu procédural.\n"
        f'export default {{ version: 1, blender: "{version}", meshes: [{names}], glb: "{b64}" }};\n'
    )
    path = os.path.join(out_dir, "studio-assets.js")
    tmp = path + ".tmp"
    with open(tmp, "w", encoding="utf-8", newline="\n") as f:
        f.write(js)
    os.replace(tmp, path)  # écriture atomique : jamais de fichier à moitié écrit
    return path


# ── Passes pré-rendues optionnelles ─────────────────────────────────────────────
def setup_render(scene, samples):
    engines = bpy.types.RenderSettings.bl_rna.properties["engine"].enum_items.keys()
    scene.render.engine = next(e for e in ("BLENDER_EEVEE_NEXT", "BLENDER_EEVEE", "CYCLES") if e in engines)
    eevee = getattr(scene, "eevee", None)
    if eevee is not None and hasattr(eevee, "taa_render_samples"):
        eevee.taa_render_samples = samples
    scene.render.film_transparent = True
    scene.render.fps = 60
    scene.view_settings.view_transform = "Filmic" if "Filmic" in [
        i.identifier for i in scene.view_settings.bl_rna.properties["view_transform"].enum_items] else "Standard"


def animate(objs, frames):
    ring_a, ring_b, ring_c, gem = objs[:4]
    # Boucle parfaite : interpolation linéaire (réglage valable de Blender 3.6 à 4.x+).
    bpy.context.preferences.edit.keyframe_new_interpolation_type = "LINEAR"
    for f, t in ((1, 0.0), (frames + 1, 1.0)):
        ring_a.rotation_euler = (math.radians(20) + 2 * math.pi * t, 0, 0)
        ring_b.rotation_euler = (0, 0, math.radians(-30) - 2 * math.pi * t)
        ring_c.rotation_euler = (math.radians(72), 2 * math.pi * t, 0)
        gem.rotation_euler = (0.4, 0, 2 * math.pi * t)
        for o in (ring_a, ring_b, ring_c, gem):
            o.keyframe_insert("rotation_euler", frame=f)


def render_passes(scene, objs, frame_obj, renders, png, webm, samples):
    os.makedirs(renders, exist_ok=True)
    frame_obj.hide_render = True
    setup_render(scene, samples)
    animate(objs, 240)
    scene.frame_set(30)
    if png:
        scene.render.image_settings.file_format = "PNG"
        scene.render.image_settings.color_mode = "RGBA"
        for label, (w, h) in (("16x9", (1920, 1080)), ("9x16", (1080, 1920))):
            scene.render.resolution_x, scene.render.resolution_y = w, h
            scene.render.filepath = os.path.join(renders, f"studio_emblem_{label}.png")
            bpy.ops.render.render(write_still=True)
            print(f"[LiveSetup] PNG : {scene.render.filepath}")
    if webm:
        # VERIFY(Blender) : FFmpeg WebM / VP9 + RGBA (alpha lu par la source Média d'OBS).
        scene.render.resolution_x = scene.render.resolution_y = 1080
        scene.frame_start, scene.frame_end = 1, 240
        scene.render.image_settings.file_format = "FFMPEG"
        scene.render.ffmpeg.format = "WEBM"
        scene.render.ffmpeg.codec = "WEBM"
        scene.render.image_settings.color_mode = "RGBA"
        scene.render.ffmpeg.constant_rate_factor = "HIGH"
        scene.render.filepath = os.path.join(renders, "studio_emblem_loop.webm")
        bpy.ops.render.render(animation=True)
        print(f"[LiveSetup] WebM : {scene.render.filepath}")


def main():
    args = parse_args()
    out = os.path.abspath(args.out)
    if not os.path.isdir(out):
        sys.exit(f"[LiveSetup] dossier de sortie introuvable : {out}")
    scene, objs, frame_obj = build_scene()

    renders = os.path.abspath(args.renders)
    os.makedirs(renders, exist_ok=True)
    glb = os.path.join(renders, "studio.glb")
    export_glb(glb)
    with open(glb, "rb") as f:
        data = f.read()
    if data[:4] != b"glTF":
        sys.exit("[LiveSetup] export glTF invalide (en-tête « glTF » absent)")
    module = write_module(out, data, [o.name for o in objs])
    verts = sum(len(o.data.vertices) for o in objs)
    print(f"[LiveSetup] OK : {len(objs)} maillages, {verts} sommets, glb {len(data) // 1024} Ko → {module}")

    if args.png or args.webm:
        render_passes(scene, objs, frame_obj, renders, args.png, args.webm, args.samples)


if __name__ == "__main__":
    main()
