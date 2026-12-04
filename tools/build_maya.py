#!/usr/bin/python3
# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 David Nunes-Childs
"""Convert the official Renderpeople Carla rig into Maya's textured, animated GLB.

Run with system Python and Pillow; --blender points to a Blender 4.2 executable.
Source files belong in the ignored build cache, not the game's public assets.
"""
from pathlib import Path
import argparse
import math
import sys

ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / "target-map-release/maya-source"
OUT = ROOT / "assets/maya.glb"
sys.path.insert(0, str(Path(__file__).resolve().parent))
import maya_choreography as choreography
FPS = choreography.FPS
END = choreography.END


def smooth(t):
    t = max(0.0, min(1.0, t))
    return t * t * (3.0 - 2.0 * t)


def prepare_maps(source):
    from PIL import Image, ImageOps
    maps = source / "prepared"
    maps.mkdir(exist_ok=True)
    for suffix, name in [("dif", "color"), ("norm", "normal"), ("gloss", "roughness")]:
        if (maps / f"{name}.png").exists():
            continue
        image = Image.open(source / f"tex/rp_carla_rigged_001_{suffix}.jpg").convert("RGB")
        image.thumbnail((4096, 4096), Image.Resampling.LANCZOS)
        if name == "roughness":
            rough = ImageOps.invert(image.convert("L")).point(lambda x: max(175, x))
            image = Image.merge("RGB", (Image.new("L", rough.size, 255), rough, Image.new("L", rough.size, 0)))
        image.save(maps / f"{name}.png", optimize=True)
    # Native 2K woven canvas maps, tiled at a physical fabric scale.
    color, normal, roughness = [], [], []
    for y in range(64):
        for x in range(64):
            weave = (4 if x%4<2 else -3) + (3 if y%4<2 else -3)
            color.append((202+weave,180+weave,139+weave))
            normal.append((128+int(8*math.sin(x*math.pi/2)),128+int(8*math.sin(y*math.pi/2)),254))
            roughness.append((255,225+weave,0))
    for name,pixels in [("cotton",color),("cotton_normal",normal),("cotton_roughness",roughness)]:
        tile=Image.new("RGB",(64,64));tile.putdata(pixels)
        image=Image.new("RGB",(2048,2048))
        for y in range(0,2048,64):
            for x in range(0,2048,64): image.paste(tile,(x,y))
        image.save(maps/f"{name}.png",optimize=True)
    print("Prepared 4K character maps and 2K woven cotton PBR maps",flush=True)


def build(source, output):
    import bpy
    import json
    from mathutils import Vector, Quaternion, Matrix

    bpy.ops.object.select_all(action="SELECT")
    bpy.ops.object.delete(use_global=False)
    bpy.ops.import_scene.fbx(filepath=str(source / "rp_carla_rigged_001_zup_t.fbx"),
                             automatic_bone_orientation=True)
    arm = next(o for o in bpy.data.objects if o.type == "ARMATURE")
    body = next(o for o in bpy.data.objects if o.type == "MESH")
    for obj in (arm, body):
        obj.animation_data_clear()
    for action in list(bpy.data.actions):
        bpy.data.actions.remove(action)
    # Convert centimetres, put the soles at zero, face toward glTF -Z, and
    # normalize her height. Apply transforms before constructing IK controls.
    arm.rotation_euler.z += math.pi
    bpy.context.view_layer.update()
    points = [body.matrix_world @ Vector(p) for p in body.bound_box]
    height = max(p.z for p in points) - min(p.z for p in points)
    factor = 1.67 / height
    arm.scale *= factor
    bpy.context.view_layer.update()
    floor = min((body.matrix_world @ Vector(p)).z for p in body.bound_box)
    arm.location.z -= floor
    bpy.ops.object.select_all(action="DESELECT")
    arm.select_set(True)
    body.select_set(True)
    bpy.context.view_layer.objects.active = arm
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
    bpy.context.view_layer.update()
    # Ensure each IK link ends at its next anatomical joint. FBX display-bone
    # lengths are not necessarily the physical lengths between joints.
    bpy.ops.object.mode_set(mode="EDIT")
    for side in ("l", "r"):
        for parent, child in [("upperarm", "lowerarm"), ("lowerarm", "hand"),
                              ("upperleg", "lowerleg"), ("lowerleg", "foot")]:
            arm.data.edit_bones[f"{parent}_{side}"].tail = arm.data.edit_bones[f"{child}_{side}"].head
    bpy.ops.object.mode_set(mode="OBJECT")

    material = bpy.data.materials.new("Maya scanned skin, hair and clothing — 4K PBR")
    material.use_nodes = True
    nodes, links = material.node_tree.nodes, material.node_tree.links
    bsdf = nodes.get("Principled BSDF")
    bsdf.inputs["Roughness"].default_value = 0.65
    def texture(name, linear=False):
        node = nodes.new("ShaderNodeTexImage")
        node.image = bpy.data.images.load(str(source / "prepared" / f"{name}.png"), check_existing=True)
        if linear:
            node.image.colorspace_settings.name = "Non-Color"
        return node
    links.new(texture("color").outputs["Color"], bsdf.inputs["Base Color"])
    normal = nodes.new("ShaderNodeNormalMap")
    normal.inputs["Strength"].default_value = 0.45
    links.new(texture("normal", True).outputs["Color"], normal.inputs["Color"])
    links.new(normal.outputs["Normal"], bsdf.inputs["Normal"])
    separate = nodes.new("ShaderNodeSeparateColor")
    links.new(texture("roughness", True).outputs["Color"], separate.inputs["Color"])
    links.new(separate.outputs["Green"], bsdf.inputs["Roughness"])
    body.data.materials.clear()
    body.data.materials.append(material)
    for polygon in body.data.polygons:
        polygon.use_smooth = True
    bpy.context.view_layer.objects.active = body
    subdivision = body.modifiers.new("Maya face and silhouette refinement", "SUBSURF")
    subdivision.levels = 1
    bpy.ops.object.modifier_apply(modifier=subdivision.name)

    def game(x, y, z):
        return Vector((x, -z, y))

    from maya_apron import create_apron
    from maya_animation import bake
    apron, apron_stats = create_apron(body,arm,source)
    couple=bpy.data.objects.new("Breakfast couple",None)
    bpy.context.collection.objects.link(couple)
    arm.parent=couple
    bpy.context.scene.render.fps=FPS
    bpy.context.scene.frame_start=1
    bpy.context.scene.frame_end=round(END*FPS)+1
    poses=[choreography.motion(frame/FPS) for frame in range(round(END*FPS)+1)]
    choreography.export_rust(ROOT/"src/maya_motion.rs",poses)
    animation_stats=bake(arm,"maya",apron)
    # The existing portrait character is Maya's husband. Preserve his meshes,
    # UVs and face masks while normalizing the rig for the shared choreography.
    existing=set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=str(ROOT/"assets/giant_expressive.glb"))
    imported=[o for o in bpy.data.objects if o not in existing]
    husband=next(o for o in imported if o.type=="ARMATURE")
    husband_meshes=[o for o in imported if o.type=="MESH"]
    for o in imported:
        o.animation_data_clear()
        if o.type=="MESH" and o.data.shape_keys: o.data.shape_keys.animation_data_clear()
    for bone in husband.pose.bones: bone.matrix_basis=Matrix.Identity(4)
    bpy.context.view_layer.update()
    worlds={o:o.matrix_world.copy() for o in [husband,*husband_meshes]}
    husband.parent=None;husband.matrix_world=worlds[husband]
    for o in husband_meshes:
        o.parent=husband;o.matrix_world=worlds[o]
    bpy.ops.object.select_all(action="DESELECT")
    husband.select_set(True)
    for o in husband_meshes: o.select_set(True)
    bpy.context.view_layer.objects.active=husband
    bpy.ops.object.transform_apply(location=True,rotation=True,scale=True)
    husband.rotation_mode="XYZ"
    husband.rotation_euler.z+=math.pi
    bpy.context.view_layer.update()
    bpy.ops.object.transform_apply(location=True,rotation=True,scale=True)
    husband.parent=couple
    from bake_husband import bake_portrait
    bake_portrait(husband_meshes,ROOT)
    animation_stats.update(bake(husband,"husband"))
    bpy.context.scene.render.fps=FPS
    bpy.context.scene.frame_start=1
    bpy.context.scene.frame_end=round(END*FPS)+1
    bpy.context.scene.frame_set(1)
    bpy.ops.object.select_all(action="DESELECT")
    couple.select_set(True);arm.select_set(True);husband.select_set(True)
    for o in husband_meshes: o.select_set(True)
    body.select_set(True)
    apron.select_set(True)
    for image in bpy.data.images:
        if image.source == "FILE" and image.has_data:
            image.pack()
    # Preserve all cloth, character and texture detail for offline cinematic rendering.
    cinematic=source/"cinematic"
    cinematic.mkdir(exist_ok=True)
    bpy.ops.wm.save_as_mainfile(filepath=str(cinematic/"couple.blend"))
    def export(destination):
        bpy.ops.export_scene.gltf(filepath=str(destination), export_format="GLB",
            use_selection=True, export_animations=True, export_frame_range=True,
            export_force_sampling=True, export_nla_strips=False,
            export_animation_mode="SCENE",
            export_anim_slide_to_zero=True,
            export_image_format="AUTO", export_apply=False)
        # Blender's scene export emits one track per animated object. The couple,
        # cloth morphs and facial tracks share one clock in the game.
        import struct
        raw=destination.read_bytes(); json_size=struct.unpack_from("<I",raw,12)[0]
        document=json.loads(raw[20:20+json_size]); binary=raw[28+json_size:]
        merged={"name":"Breakfast couple and tray choreography","samplers":[],"channels":[]}
        for animation in document.get("animations",[]):
            offset=len(merged["samplers"]); merged["samplers"].extend(animation["samplers"])
            for channel in animation["channels"]:
                channel["sampler"]+=offset; merged["channels"].append(channel)
        document["animations"]=[merged]
        encoded=json.dumps(document,separators=(",",":")).encode()
        encoded+=b" "*((-len(encoded))%4)
        packed=struct.pack("<III",0x46546c67,2,28+len(encoded)+len(binary))
        packed+=struct.pack("<II",len(encoded),0x4e4f534a)+encoded
        packed+=struct.pack("<II",len(binary),0x004e4942)+binary
        destination.write_bytes(packed)
    export(cinematic/"maya-high.glb")
    high_triangles=sum(sum(len(p.vertices)-2 for p in o.data.polygons) for o in [body,apron,*husband_meshes])
    for obj,ratio in [(body,0.50),(apron,0.22)]:
        bpy.context.view_layer.objects.active=obj
        if obj.data.shape_keys: obj.shape_key_clear()
        decimate=obj.modifiers.new("Runtime silhouette preserving simplification","DECIMATE")
        decimate.ratio=ratio;decimate.use_collapse_triangulate=True
        bpy.ops.object.modifier_apply(modifier=decimate.name)
    export(output)
    runtime_triangles=sum(sum(len(p.vertices)-2 for p in o.data.polygons) for o in [body,apron,*husband_meshes])
    stats = {"source": "Renderpeople Carla rigged 001", "height_metres": 1.67,
             "vertices": len(body.data.vertices), "triangles": sum(len(p.vertices)-2 for p in body.data.polygons),
             "bones": len(arm.data.bones), "texture_size": 4096,
             "animation_seconds": END, "bytes": output.stat().st_size,
             **apron_stats, **animation_stats, "cinematic_triangles":high_triangles,"runtime_triangles":runtime_triangles,"triangle_reduction_percent":100*(1-runtime_triangles/high_triangles)}
    (source / "maya-stats.json").write_text(json.dumps(stats, indent=2))
    print("MAYA_BUILD", json.dumps(stats), flush=True)


if __name__ == "__main__":
    if "--" in sys.argv:
        build(SOURCE, OUT)
    else:
        import subprocess
        parser = argparse.ArgumentParser(description=__doc__)
        parser.add_argument("--blender", type=Path, default=SOURCE / "blender-4.2.0-linux-x64/blender")
        args = parser.parse_args()
        prepare_maps(SOURCE)
        subprocess.run([str(args.blender), "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(Path(__file__).resolve()), "--"], check=True)
