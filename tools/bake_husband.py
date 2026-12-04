# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 David Nunes-Childs
"""Bake the portrait directly into a dedicated head atlas, preserving the 3D scan and UV detail."""
from pathlib import Path
import re

def bake_portrait(meshes,root:Path):
    import bpy
    body=next(o for o in meshes if o.name=="renderpeople_nathan_Surface")
    native=next(n.image for n in body.data.materials[0].node_tree.nodes if n.type=="TEX_IMAGE" and n.image)
    correction=[float(x) for x in re.search(r"= \[([^]]+)\]",(root/"src/face_calibration.rs").read_text()).group(1).split(",")]
    # Separate the head at the neck, retaining weights, portrait UVs and source vertex masks.
    bpy.ops.object.select_all(action="DESELECT");body.select_set(True);bpy.context.view_layer.objects.active=body
    print("HUSBAND_HEAD_BOUNDS",min(v.co.z for v in body.data.vertices),max(v.co.z for v in body.data.vertices),flush=True)
    bpy.ops.object.mode_set(mode="EDIT");bpy.ops.mesh.select_all(action="DESELECT");bpy.ops.object.mode_set(mode="OBJECT")
    for v in body.data.vertices:v.select=v.co.z>1.43
    bpy.ops.object.mode_set(mode="EDIT");bpy.ops.mesh.separate(type="SELECTED");bpy.ops.object.mode_set(mode="OBJECT")
    head=next(o for o in bpy.context.selected_objects if o!=body);head.name="Husband high definition head";meshes.append(head)
    native_layer=head.data.uv_layers.new(name="NativeSkinUV")
    for a,b in zip(native_layer.data,head.data.uv_layers[0].data):a.uv=b.uv
    uvs=[uv.uv.copy() for uv in head.data.uv_layers[0].data]
    lo=[min(v[i] for v in uvs) for i in (0,1)];hi=[max(v[i] for v in uvs) for i in (0,1)]
    for uv in head.data.uv_layers[0].data:
        uv.uv=((uv.uv.x-lo[0])/(hi[0]-lo[0])*.96+.02,(uv.uv.y-lo[1])/(hi[1]-lo[1])*.96+.02)
    atlases={}
    for obj,size,tag in [(body,2048,"body"),(head,2048,"head")]:
        material=bpy.data.materials.new("Husband direct portrait bake "+tag);material.use_nodes=True
        nodes=material.node_tree.nodes;links=material.node_tree.links;nodes.clear()
        output=nodes.new("ShaderNodeOutputMaterial");emit=nodes.new("ShaderNodeEmission");links.new(emit.outputs[0],output.inputs["Surface"])
        base=nodes.new("ShaderNodeTexImage");base.image=native
        uv0=nodes.new("ShaderNodeUVMap");uv0.uv_map="NativeSkinUV" if obj==head else obj.data.uv_layers[0].name
        links.new(uv0.outputs[0],base.inputs["Vector"])
        photo=nodes.new("ShaderNodeTexImage");photo.image=bpy.data.images.load(str(root/"assets/reconstructed/face.png"),check_existing=True)
        uv1=nodes.new("ShaderNodeUVMap");uv1.uv_map=obj.data.uv_layers[1].name;links.new(uv1.outputs[0],photo.inputs["Vector"])
        gamma=nodes.new("ShaderNodeGamma");gamma.inputs["Gamma"].default_value=correction[3];links.new(photo.outputs["Color"],gamma.inputs["Color"])
        multiply=nodes.new("ShaderNodeVectorMath");multiply.operation="MULTIPLY";multiply.inputs[1].default_value=correction[:3];links.new(gamma.outputs[0],multiply.inputs[0])
        color=nodes.new("ShaderNodeVertexColor");color.layer_name=obj.data.color_attributes[0].name
        weight=nodes.new("ShaderNodeMath");weight.operation="MULTIPLY";weight.inputs[1].default_value=.65;links.new(color.outputs["Alpha"],weight.inputs[0])
        mix=nodes.new("ShaderNodeMixRGB");links.new(weight.outputs[0],mix.inputs[0]);links.new(base.outputs["Color"],mix.inputs[1]);links.new(multiply.outputs[0],mix.inputs[2]);links.new(mix.outputs[0],emit.inputs["Color"])
        image=bpy.data.images.new("Husband detailed "+tag,width=size,height=size,alpha=True)
        target=nodes.new("ShaderNodeTexImage");target.image=image;nodes.active=target;target.select=True
        obj.data.materials.clear();obj.data.materials.append(material)
        for polygon in obj.data.polygons:polygon.material_index=0
        obj.data.uv_layers.active_index=0
        bpy.ops.object.select_all(action="DESELECT");obj.select_set(True);bpy.context.view_layer.objects.active=obj
        bpy.context.scene.render.engine="CYCLES";bpy.context.scene.cycles.device="CPU";bpy.context.scene.cycles.samples=1
        bpy.ops.object.bake(type="EMIT",use_clear=True,margin=8)
        atlas=root/f"target-map-release/maya-source/prepared/husband_{tag}.png";image.filepath_raw=str(atlas);image.file_format="PNG";image.save()
        image=bpy.data.images.load(str(atlas),check_existing=False);atlases[tag]=image
        opaque=bpy.data.materials.new("Husband opaque detailed "+tag);opaque.use_nodes=True
        bsdf=opaque.node_tree.nodes.get("Principled BSDF");bsdf.inputs["Roughness"].default_value=.58
        texture=opaque.node_tree.nodes.new("ShaderNodeTexImage");texture.image=image;opaque.node_tree.links.new(texture.outputs["Color"],bsdf.inputs["Base Color"])
        obj.data.materials.clear();obj.data.materials.append(opaque)
        for attribute in list(obj.data.color_attributes):obj.data.color_attributes.remove(attribute)
        image.pack()
    for obj in meshes:
        if obj.name=="VideoFace":
            for uv in obj.data.uv_layers[0].data:uv.uv=((uv.uv.x-lo[0])/(hi[0]-lo[0])*.96+.02,(uv.uv.y-lo[1])/(hi[1]-lo[1])*.96+.02)
            for material in obj.data.materials:
                for node in material.node_tree.nodes:
                    if node.type=="TEX_IMAGE" and node.image:node.image=atlases["head"]
    print("HUSBAND_PORTRAIT: dedicated 2K head atlas, directly rebaked from original portrait",flush=True)
