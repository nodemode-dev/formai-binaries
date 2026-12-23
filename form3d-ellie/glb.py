"""A small GLB reader for build.py: accessors, a clip's pose, and the skinned, morphed meshes at that pose."""

from __future__ import annotations

import json
import struct
from pathlib import Path

import numpy as np

COMPONENT = {5120: "i1", 5121: "u1", 5122: "<i2", 5123: "<u2", 5125: "<u4", 5126: "<f4"}
WIDTH = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}


class G:
    def __init__(self, path: Path):
        d = Path(path).read_bytes()
        n = struct.unpack("<I", d[12:16])[0]
        self.j = json.loads(d[20:20 + n])
        size = struct.unpack("<I", d[20 + n:24 + n])[0]
        self.b = d[28 + n:28 + n + size]
        self.nodes = self.j["nodes"]
        self.parent = [-1] * len(self.nodes)
        for i, node in enumerate(self.nodes):
            for c in node.get("children", []):
                self.parent[c] = i
        self.order, stack = [], [i for i, p in enumerate(self.parent) if p < 0]
        while stack:
            i = stack.pop()
            self.order.append(i)
            stack += self.nodes[i].get("children", [])
        self.cache: dict[int, np.ndarray] = {}

    def acc(self, i: int) -> np.ndarray:
        if i not in self.cache:
            a = self.j["accessors"][i]
            kind, width = np.dtype(COMPONENT[a["componentType"]]), WIDTH[a["type"]]
            if a.get("normalized"):
                raise SystemExit("an accessor of a kind this reader does not know")
            rows = self.part(a, kind, a["count"], width) if "bufferView" in a else np.zeros((a["count"], width), kind)
            if "sparse" in a:
                s = a["sparse"]
                rows = rows.copy()
                rows[self.part(s["indices"], np.dtype(COMPONENT[s["indices"]["componentType"]]), s["count"], 1)[:, 0]] = self.part(s["values"], kind, s["count"], width)
            self.cache[i] = rows
        return self.cache[i]

    def part(self, at: dict, kind, count: int, width: int) -> np.ndarray:
        v = self.j["bufferViews"][at["bufferView"]]
        if v.get("byteStride", kind.itemsize * width) != kind.itemsize * width:
            raise SystemExit("an accessor of a kind this reader does not know")
        return np.frombuffer(self.b, kind, count * width, v.get("byteOffset", 0) + at.get("byteOffset", 0)).reshape(-1, width)

    def state(self, clips: list[dict], seconds: float):
        """Every node's world matrix and morph weights with `clips` played over the default pose."""
        move = [np.array(n.get("translation", [0, 0, 0]), float) for n in self.nodes]
        turn = [np.array(n.get("rotation", [0, 0, 0, 1]), float) for n in self.nodes]
        size = [np.array(n.get("scale", [1, 1, 1]), float) for n in self.nodes]
        weights = [np.array(n.get("weights") or ("mesh" in n and self.j["meshes"][n["mesh"]].get("weights")) or [], float) for n in self.nodes]
        for clip in clips:
            for c in clip["channels"]:
                s = clip["samplers"][c["sampler"]]
                times, values = self.acc(s["input"])[:, 0], self.acc(s["output"])
                node, path = c["target"]["node"], c["target"]["path"]
                values = values.reshape(len(times), -1).astype(float)
                k = int(np.clip(np.searchsorted(times, seconds + 1e-6) - 1, 0, len(times) - 1))
                k2 = min(k + 1, len(times) - 1)
                f = 0.0 if k2 == k or s.get("interpolation") == "STEP" else float(np.clip((seconds - times[k]) / (times[k2] - times[k]), 0, 1))
                a, b = values[k], values[k2]
                if path == "rotation" and a @ b < 0:
                    b = -b
                r = a * (1 - f) + b * f
                {"translation": move, "rotation": turn, "scale": size, "weights": weights}[path][node] = r / np.linalg.norm(r) if path == "rotation" else r
        world: list = [None] * len(self.nodes)
        for i in self.order:
            x, y, z, w = turn[i]
            m = np.eye(4)
            m[:3, :3] = np.array([
                [1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
                [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
                [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)],
            ]) * size[i]
            m[:3, 3] = move[i]
            world[i] = m if self.parent[i] < 0 else world[self.parent[i]] @ m
        return world, weights

    def meshes(self, world, weights):
        """(mesh name, primitive, posed points, triangles) of every primitive."""
        skin = self.j["skins"][0]
        inverse = self.acc(skin["inverseBindMatrices"]).reshape(-1, 4, 4).transpose(0, 2, 1)
        joints = np.stack([world[j] @ inverse[k] for k, j in enumerate(skin["joints"])])
        for i, n in enumerate(self.nodes):
            if "mesh" not in n:
                continue
            mesh = self.j["meshes"][n["mesh"]]
            for k, p in enumerate(mesh["primitives"]):
                a = p["attributes"]
                points = self.acc(a["POSITION"]).astype(float)
                for t, target in enumerate(p.get("targets", [])):
                    if weights[i][t]:
                        points = points + weights[i][t] * self.acc(target["POSITION"])
                w = self.acc(a["WEIGHTS_0"]).astype(float)
                blend = np.einsum("vk,vkij->vij", w / w.sum(1, keepdims=True), joints[self.acc(a["JOINTS_0"])])
                yield mesh["name"], k, (blend[:, :3, :3] @ points[:, :, None])[:, :, 0] + blend[:, :3, 3], self.acc(p["indices"])[:, 0].reshape(-1, 3)
