// Pure topology helpers for the graph view: layout (layered via dagre, or a deterministic
// force simulation), conversion to Svelte Flow nodes/edges with cluster group nodes, and
// dependency highlighting. No DOM or Svelte imports so everything here is unit-tested.

import dagre from "@dagrejs/dagre";
import type { Cluster, ClusterKind, Graph, GraphEdge, GraphNode, PortEntry } from "./types";

export const NODE_W = 236;
export const NODE_H = 72;
export const PAD = 22;
export const HEADER = 34;
export { FIT_PADDING, needsMiniMap } from "./flow";

export type LayoutMode = "layered" | "force";
/** Bound the synchronous quadratic simulation so large graphs stay responsive. */
export const FORCE_NODE_LIMIT = 100;
export const layoutModeFor = (nodeCount: number, requested: LayoutMode): LayoutMode => requested === "force" && nodeCount > FORCE_NODE_LIMIT ? "layered" : requested;
export type Point = { x: number; y: number };
/** Centre positions by node id. */
export type Positions = Map<string, Point>;

export const groupId = (clusterId: string) => `cluster:${clusterId}`;

export const CLUSTER_LABEL: Record<ClusterKind, string> = {
  compose: "Compose",
  kubernetes: "Kubernetes",
  supervisor: "Supervisor",
  workspace: "Workspace",
  git: "Git repo",
};

/** Search only displayed topology metadata, never process command lines. Explicit numeric
 *  selectors distinguish :3000 from :30001 and PID 42 from PID 420. Terms combine with AND. */
export function graphNodeMatches(node: GraphNode, query: string): boolean {
  const terms = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  if (!terms.length) return true;
  const pids = new Set([node.root_pid, ...node.pids].filter((pid): pid is number => pid !== null));
  const ports = new Set(node.ports.map((port) => port.port));
  const text = [
    node.label, node.subtitle, node.id, node.project, node.project_root, node.cluster,
    node.framework?.name, node.framework?.category, node.container?.image, node.container?.name,
    node.container?.compose_project, node.container?.compose_service,
    ...node.ports.flatMap((port) => [String(port.port), port.protocol]), ...[...pids].map(String),
  ].filter(Boolean).join(" ").toLowerCase();
  return terms.every((term) => {
    const explicit = /^(pid|port):(\d+)$/.exec(term);
    const shortPort = /^:(\d+)$/.exec(term);
    if (explicit || shortPort) {
      const value = Number(explicit?.[2] ?? shortPort![1]);
      return Number.isSafeInteger(value) && (explicit?.[1] === "pid" ? pids : ports).has(value);
    }
    return text.includes(term);
  });
}

/** A search result includes matched services and their immediate observed neighbours, so
 *  the graph keeps useful context without treating transitive dependencies as matches. */
export function graphForQuery(graph: Graph | null, query: string): Graph | null {
  if (!graph || !query.trim()) return graph;
  const existing = new Set(graph.nodes.map((node) => node.id));
  const matches = new Set(graph.nodes.filter((node) => graphNodeMatches(node, query)).map((node) => node.id));
  const retained = new Set(matches);
  for (const edge of graph.edges) {
    if (!existing.has(edge.from) || !existing.has(edge.to)) continue;
    if (matches.has(edge.from) || matches.has(edge.to)) { retained.add(edge.from); retained.add(edge.to); }
  }
  const nodes = graph.nodes.filter((node) => retained.has(node.id));
  const edges = graph.edges.filter((edge) => retained.has(edge.from) && retained.has(edge.to));
  const clusters = graph.clusters.map((cluster) => ({ ...cluster, nodes: cluster.nodes.filter((id) => retained.has(id)) }))
    .filter((cluster) => cluster.nodes.length > 0);
  return { ...graph, nodes, edges, clusters, stats: { nodes: nodes.length, edges: edges.length, clusters: clusters.length,
    connections: edges.reduce((sum, edge) => sum + edge.connections, 0) } };
}

/** Nodes with no links and no cluster: laid out in a tidy grid instead of one long rank. */
export function isolated(g: Graph): Set<string> {
  const linked = new Set(g.edges.flatMap((e) => [e.from, e.to]));
  return new Set(g.nodes.filter((n) => !n.cluster && !linked.has(n.id)).map((n) => n.id));
}

/** Rank direction for the layered layout: left→right, or top→bottom on narrow screens. */
export type LayerDirection = "LR" | "TB";

/** Width (px) under which the layered layout runs top→bottom so nodes are not cut off. */
export const NARROW_GRAPH_WIDTH = 640;

export function directionForWidth(width: number): LayerDirection {
  return width > 0 && width < NARROW_GRAPH_WIDTH ? "TB" : "LR";
}

/** Layered layout inside each observed component (left→right, or top→bottom when narrow).
 *  Disconnected services and clusters are packed together instead of adding long empty
 *  ranks to the whole graph. */
export function layered(g: Graph, direction: LayerDirection = "LR"): Positions {
  return packComponents(g, "layered", 260, direction);
}

const COMPONENT_GAP = 40;
const compareId = (a: { id: string }, b: { id: string }) => a.id < b.id ? -1 : a.id > b.id ? 1 : 0;

/** Existing edges and existing cluster membership are the only associations used here.
 *  In particular, a nearby card or a matching label never creates a relationship. */
function connectedComponents(g: Graph): Graph[] {
  const parent = new Map(g.nodes.map((n) => [n.id, n.id]));
  const find = (id: string): string => {
    let root = id;
    while (parent.get(root) !== root) root = parent.get(root)!;
    while (id !== root) { const next = parent.get(id)!; parent.set(id, root); id = next; }
    return root;
  };
  const join = (a: string, b: string) => {
    if (!parent.has(a) || !parent.has(b)) return;
    const ar = find(a), br = find(b);
    if (ar !== br) parent.set(br, ar);
  };
  for (const edge of g.edges) join(edge.from, edge.to);
  const firstByCluster = new Map<string, string>();
  for (const node of g.nodes) {
    if (!node.cluster) continue;
    const first = firstByCluster.get(node.cluster);
    if (first) join(first, node.id);
    else firstByCluster.set(node.cluster, node.id);
  }
  for (const cluster of g.clusters) {
    const members = cluster.nodes.filter((id) => parent.has(id));
    for (const id of members.slice(1)) join(members[0], id);
  }
  const groups = new Map<string, Graph>();
  for (const node of g.nodes) {
    const root = find(node.id);
    if (!groups.has(root)) groups.set(root, { ...g, nodes: [], edges: [], clusters: [] });
    groups.get(root)!.nodes.push(node);
  }
  for (const edge of g.edges) {
    if (parent.has(edge.from) && parent.has(edge.to)) groups.get(find(edge.from))!.edges.push(edge);
  }
  for (const cluster of g.clusters) {
    const first = cluster.nodes.find((id) => parent.has(id));
    if (first) groups.get(find(first))!.clusters.push(cluster);
  }
  for (const group of groups.values()) {
    group.nodes.sort(compareId);
    group.edges.sort(compareId);
    group.clusters.sort(compareId);
  }
  return [...groups.values()];
}

/** Include the actual cluster hull, including its title, when packing a component. */
function componentBounds(g: Graph, positions: Positions) {
  const points = [...positions.values()];
  let x = Math.min(...points.map((p) => p.x)) - NODE_W / 2;
  let y = Math.min(...points.map((p) => p.y)) - NODE_H / 2;
  let right = Math.max(...points.map((p) => p.x)) + NODE_W / 2;
  let bottom = Math.max(...points.map((p) => p.y)) + NODE_H / 2;
  for (const cluster of g.clusters) {
    const members = cluster.nodes.map((id) => positions.get(id)).filter((p): p is Point => !!p);
    if (!members.length) continue;
    x = Math.min(x, Math.min(...members.map((p) => p.x)) - NODE_W / 2 - PAD);
    y = Math.min(y, Math.min(...members.map((p) => p.y)) - NODE_H / 2 - PAD - HEADER);
    right = Math.max(right, Math.max(...members.map((p) => p.x)) + NODE_W / 2 + PAD);
    bottom = Math.max(bottom, Math.max(...members.map((p) => p.y)) + NODE_H / 2 + PAD);
  }
  return { x, y, width: right - x, height: bottom - y };
}

function packComponents(g: Graph, mode: LayoutMode, iterations = 260, direction: LayerDirection = "LR"): Positions {
  const blocks = connectedComponents(g).map((component) => {
    // Avoid a graph engine/simulation per isolated service, including large all-services scans.
    const positions = component.nodes.length === 1
      ? new Map([[component.nodes[0].id, { x: NODE_W / 2, y: NODE_H / 2 }]])
      : mode === "force" ? forceConnected(component, iterations) : layeredConnected(component, direction);
    return { component, positions, bounds: componentBounds(component, positions) };
  });
  if (!blocks.length) return new Map();
  // Tall/wide blocks first makes rows compact; identity breaks ties independently of scan order.
  blocks.sort((a, b) => b.bounds.height - a.bounds.height || b.bounds.width - a.bounds.width || compareId(a.component.nodes[0], b.component.nodes[0]));
  const area = blocks.reduce((sum, b) => sum + (b.bounds.width + COMPONENT_GAP) * (b.bounds.height + COMPONENT_GAP), 0);
  // A portrait screen packs into fewer, taller columns.
  const aspect = direction === "TB" ? 0.5 : 1.6;
  const columns = Math.max(1, Math.round((Math.sqrt(area * aspect) + COMPONENT_GAP) / (NODE_W + COMPONENT_GAP)));
  const widest = Math.max(...blocks.map((b) => b.bounds.width));
  // Leave room for one card beside the widest group, so a short service can use that strip.
  const beside = blocks.length > 1 ? COMPONENT_GAP + NODE_W : 0;
  const rowWidth = Math.max(widest + beside, columns * (NODE_W + COMPONENT_GAP) - COMPONENT_GAP);
  // Free rectangles. A short group can sit under another short group, beside a taller one,
  // instead of leaving that strip empty and starting a new row below the tall group.
  type Free = { x: number; y: number; w: number; h: number };
  const placed: Free[] = [];
  const free: Free[] = [{ x: 0, y: 0, w: rowWidth, h: Number.POSITIVE_INFINITY }];
  const out: Positions = new Map();
  const bottomOf = () => placed.reduce((max, box) => Math.max(max, box.y + box.h), 0);
  const refreshFloor = () => {
    for (let i = free.length - 1; i >= 0; i--) {
      const slot = free[i];
      if (slot.h === Number.POSITIVE_INFINITY && slot.x === 0 && slot.w === rowWidth && slot.y > 0) free.splice(i, 1);
    }
    const bottom = bottomOf();
    if (bottom > 0) free.push({ x: 0, y: bottom + COMPONENT_GAP, w: rowWidth, h: Number.POSITIVE_INFINITY });
  };
  for (const block of blocks) {
    const w = block.bounds.width, h = block.bounds.height;
    let best = -1;
    for (let i = 0; i < free.length; i++) {
      const slot = free[i];
      if (w > slot.w + 0.5 || h > slot.h) continue;
      if (best < 0) { best = i; continue; }
      const chosen = free[best];
      if (slot.y < chosen.y || (slot.y === chosen.y && slot.x < chosen.x)) best = i;
    }
    let x: number, y: number;
    if (best < 0) {
      x = 0;
      y = bottomOf() === 0 ? 0 : bottomOf() + COMPONENT_GAP;
    } else {
      const slot = free.splice(best, 1)[0];
      x = slot.x;
      y = slot.y;
      const rightW = slot.w - w - COMPONENT_GAP;
      if (rightW > 1) free.push({ x: x + w + COMPONENT_GAP, y, w: rightW, h: slot.h });
      // Only as far as a taller neighbour. Past that, the floor slot starts the next row.
      let limit = y + h;
      for (const box of placed) {
        const beside = box.x + box.w + COMPONENT_GAP <= x + 0.5 || x + w + COMPONENT_GAP <= box.x + 0.5;
        if (beside && box.y < y + h && y < box.y + box.h) limit = Math.max(limit, box.y + box.h);
      }
      const belowH = limit - (y + h + COMPONENT_GAP);
      if (belowH > 1) free.push({ x, y: y + h + COMPONENT_GAP, w, h: belowH });
    }
    for (const [id, point] of block.positions) {
      out.set(id, { x: x + point.x - block.bounds.x, y: y + point.y - block.bounds.y });
    }
    placed.push({ x, y, w, h });
    refreshFloor();
  }
  return out;
}

function layeredConnected(g: Graph, direction: LayerDirection = "LR"): Positions {
  const d = new dagre.graphlib.Graph({ compound: true, multigraph: false });
  d.setGraph(direction === "TB"
    ? { rankdir: "TB", nodesep: 24, ranksep: 70, marginx: 16, marginy: 16 }
    : { rankdir: "LR", nodesep: 34, ranksep: 110, marginx: 24, marginy: 24 });
  d.setDefaultEdgeLabel(() => ({}));
  const present = new Set(g.nodes.map((n) => n.id));
  for (const c of g.clusters) if (c.nodes.some((id) => present.has(id))) d.setNode(groupId(c.id), {});
  for (const n of g.nodes) {
    d.setNode(n.id, { width: NODE_W, height: NODE_H + (n.cluster ? 8 : 0) });
    if (n.cluster && d.hasNode(groupId(n.cluster))) d.setParent(n.id, groupId(n.cluster));
  }
  for (const e of g.edges) if (present.has(e.from) && present.has(e.to) && e.from !== e.to) d.setEdge(e.from, e.to);
  dagre.layout(d);
  const out: Positions = new Map();
  for (const n of g.nodes) {
    const p = d.node(n.id) as { x: number; y: number } | undefined;
    out.set(n.id, { x: p?.x ?? 0, y: p?.y ?? 0 });
  }
  return out;
}

/** Deterministic force-directed layout seeded from the layered one: springs along edges,
 *  repulsion between nodes, a pull towards each cluster's centroid so groups stay tight, and
 *  gravity so unconnected nodes stay on screen. */
export function force(g: Graph, iterations = 260): Positions {
  if (g.nodes.length > FORCE_NODE_LIMIT) return layered(g);
  return packComponents(g, "force", iterations);
}

function forceConnected(g: Graph, iterations: number): Positions {
  const pos = layeredConnected(g);
  const ids = g.nodes.map((n) => n.id);
  const cluster = new Map(g.nodes.map((n) => [n.id, n.cluster]));
  const k = 280;
  let temp = 60;
  for (let it = 0; it < iterations; it++) {
    const disp = new Map(ids.map((id) => [id, { x: 0, y: 0 }]));
    for (let i = 0; i < ids.length; i++) {
      for (let j = i + 1; j < ids.length; j++) {
        const a = pos.get(ids[i])!, b = pos.get(ids[j])!;
        let dx = a.x - b.x, dy = a.y - b.y;
        let dist = Math.hypot(dx, dy);
        if (dist < 1) { dx = 1; dy = 0.5; dist = 1.1; }
        const same = cluster.get(ids[i]) && cluster.get(ids[i]) === cluster.get(ids[j]);
        const f = ((same ? 0.7 : 1.4) * k * k) / dist;
        const da = disp.get(ids[i])!, db = disp.get(ids[j])!;
        da.x += (dx / dist) * f; da.y += (dy / dist) * f;
        db.x -= (dx / dist) * f; db.y -= (dy / dist) * f;
      }
    }
    for (const e of g.edges) {
      const a = pos.get(e.from), b = pos.get(e.to);
      if (!a || !b || e.from === e.to) continue;
      const dx = a.x - b.x, dy = a.y - b.y;
      const dist = Math.max(1, Math.hypot(dx, dy));
      const f = (dist * dist) / k;
      const da = disp.get(e.from)!, db = disp.get(e.to)!;
      da.x -= (dx / dist) * f; da.y -= (dy / dist) * f;
      db.x += (dx / dist) * f; db.y += (dy / dist) * f;
    }
    for (const c of g.clusters) {
      const members = c.nodes.filter((id) => pos.has(id));
      if (members.length < 2) continue;
      const cx = members.reduce((s, id) => s + pos.get(id)!.x, 0) / members.length;
      const cy = members.reduce((s, id) => s + pos.get(id)!.y, 0) / members.length;
      for (const id of members) {
        const p = pos.get(id)!, d = disp.get(id)!;
        d.x += (cx - p.x) * 0.8; d.y += (cy - p.y) * 0.8;
      }
    }
    // Gentle gravity beyond a radius: without it, nodes with no edges (and separate
    // components) are pushed thousands of px apart and the fitted graph looks empty.
    const gx = ids.reduce((s, id) => s + pos.get(id)!.x, 0) / ids.length;
    const gy = ids.reduce((s, id) => s + pos.get(id)!.y, 0) / ids.length;
    const radius = k * Math.sqrt(ids.length);
    for (const id of ids) {
      const p = pos.get(id)!, d = disp.get(id)!;
      const r = Math.hypot(gx - p.x, gy - p.y);
      if (r > radius) { d.x += ((gx - p.x) / r) * (r - radius) * 2; d.y += ((gy - p.y) / r) * (r - radius) * 2; }
    }
    for (const id of ids) {
      const p = pos.get(id)!, d = disp.get(id)!;
      const len = Math.max(1, Math.hypot(d.x, d.y));
      p.x += (d.x / len) * Math.min(len, temp);
      p.y += (d.y / len) * Math.min(len, temp);
    }
    temp = Math.max(2, temp * 0.97);
  }
  // A workspace of sibling services has almost no edges between them, so repulsion
  // leaves a cloud whose corner is empty. Seat those siblings on a board; a real
  // dependency chain keeps the positions the simulation already gave it.
  settleLooseClusters(pos, g);
  packStrays(pos, g);
  seatLeaves(pos, g);
  for (let pass = 0; pass < 6; pass++) {
    separate(pos, 24);
    if (!nudgeDownstream(pos, g)) break;
  }
  return pos;
}

/** Seat a cluster on a compact board when its members are peers, not a dependency chain. */
function settleLooseClusters(pos: Positions, g: Graph) {
  const byId = new Map(g.nodes.map((n) => [n.id, n]));
  const stepX = NODE_W + 32;
  const stepY = NODE_H + 20;
  for (const cluster of g.clusters) {
    const members = cluster.nodes.filter((id) => pos.has(id));
    if (members.length < 3) continue;
    const member = new Set(members);
    const internal = g.edges.filter((e) => e.from !== e.to && member.has(e.from) && member.has(e.to)).length;
    if (internal >= members.length - 1) continue;
    const ordered = [...members].sort((a, b) => {
      const la = byId.get(a)?.label ?? a, lb = byId.get(b)?.label ?? b;
      return la < lb ? -1 : la > lb ? 1 : a < b ? -1 : a > b ? 1 : 0;
    });
    const cols = Math.ceil(Math.sqrt(ordered.length));
    const rows = Math.ceil(ordered.length / cols);
    const cx = ordered.reduce((sum, id) => sum + pos.get(id)!.x, 0) / ordered.length;
    const cy = ordered.reduce((sum, id) => sum + pos.get(id)!.y, 0) / ordered.length;
    const originX = cx - ((cols - 1) * stepX) / 2;
    const originY = cy - ((rows - 1) * stepY) / 2;
    ordered.forEach((id, index) => {
      const p = pos.get(id)!;
      p.x = originX + (index % cols) * stepX;
      p.y = originY + Math.floor(index / cols) * stepY;
    });
  }
}

/** Other services in the same picture sit in a grid under the workspace, not a cloud around it. */
function packStrays(pos: Positions, g: Graph) {
  const board = looseMembers(pos, g);
  if (!board.size) return;
  const degree = new Map<string, number>();
  for (const id of pos.keys()) degree.set(id, 0);
  for (const e of g.edges) {
    if (e.from === e.to || !pos.has(e.from) || !pos.has(e.to)) continue;
    degree.set(e.from, (degree.get(e.from) ?? 0) + 1);
    degree.set(e.to, (degree.get(e.to) ?? 0) + 1);
  }
  const byId = new Map(g.nodes.map((n) => [n.id, n]));
  const strays = [...pos.keys()].filter((id) => !board.has(id) && (degree.get(id) ?? 0) !== 1);
  if (!strays.length) return;
  const stepX = NODE_W + 32;
  const stepY = NODE_H + 20;
  const cols = Math.max(1, Math.ceil(Math.sqrt(strays.length)));
  const left = Math.min(...[...board].map((id) => pos.get(id)!.x));
  const below = Math.max(...[...board].map((id) => pos.get(id)!.y)) + stepY + 28;
  strays.sort((a, b) => {
    const la = byId.get(a)?.label ?? a, lb = byId.get(b)?.label ?? b;
    return la < lb ? -1 : la > lb ? 1 : a < b ? -1 : a > b ? 1 : 0;
  }).forEach((id, index) => {
    const p = pos.get(id)!;
    p.x = left + (index % cols) * stepX;
    p.y = below + Math.floor(index / cols) * stepY;
  });
}

function looseMembers(pos: Positions, g: Graph): Set<string> {
  const ids = new Set<string>();
  for (const cluster of g.clusters) {
    const members = cluster.nodes.filter((id) => pos.has(id));
    if (members.length < 3) continue;
    const member = new Set(members);
    const internal = g.edges.filter((e) => e.from !== e.to && member.has(e.from) && member.has(e.to)).length;
    if (internal >= members.length - 1) continue;
    for (const id of members) ids.add(id);
  }
  return ids;
}

/** Put a leaf caller or remote host one hop from the service it actually touches,
 *  outside a workspace board so the link stays short. */
function seatLeaves(pos: Positions, g: Graph) {
  const clusterOf = new Map(g.nodes.map((n) => [n.id, n.cluster]));
  const degree = new Map<string, number>();
  for (const id of pos.keys()) degree.set(id, 0);
  const edges = g.edges.filter((e) => e.from !== e.to && pos.has(e.from) && pos.has(e.to));
  for (const e of edges) {
    degree.set(e.from, (degree.get(e.from) ?? 0) + 1);
    degree.set(e.to, (degree.get(e.to) ?? 0) + 1);
  }
  const hop = NODE_W + 96;
  const row = NODE_H + 20;
  for (const e of edges) {
    if ((degree.get(e.from) ?? 0) !== 1 || (degree.get(e.to) ?? 0) !== 1) continue;
    if (clusterOf.get(e.from) || clusterOf.get(e.to)) continue;
    const a = pos.get(e.from)!, b = pos.get(e.to)!;
    b.x = a.x + hop;
    b.y = a.y;
  }
  const spanOf = new Map<string, { min: number; max: number }>();
  for (const cluster of g.clusters) {
    const xs = cluster.nodes.filter((id) => pos.has(id)).map((id) => pos.get(id)!.x);
    if (xs.length) spanOf.set(cluster.id, { min: Math.min(...xs), max: Math.max(...xs) });
  }
  type Seat = { id: string; y: number };
  const columns = new Map<string, { side: "left" | "right"; x: number; seats: Seat[] }>();
  const add = (key: string, side: "left" | "right", x: number, id: string, y: number) => {
    const bag = columns.get(key) ?? { side, x, seats: [] };
    bag.seats.push({ id, y });
    columns.set(key, bag);
  };
  for (const e of edges) {
    const fromDeg = degree.get(e.from) ?? 0, toDeg = degree.get(e.to) ?? 0;
    const fromC = clusterOf.get(e.from) ?? null, toC = clusterOf.get(e.to) ?? null;
    if (fromDeg === 1 && toDeg === 1 && !fromC && !toC) continue;
    if (fromDeg === 1 && !fromC && (toC || toDeg > 1)) {
      const span = toC ? spanOf.get(toC) : undefined;
      const anchor = pos.get(e.to)!;
      add((toC ?? e.to) + "|left", "left", (span ? span.min : anchor.x) - hop, e.from, anchor.y);
    } else if (toDeg === 1 && !toC && (fromC || fromDeg > 1)) {
      const span = fromC ? spanOf.get(fromC) : undefined;
      const anchor = pos.get(e.from)!;
      add((fromC ?? e.from) + "|right", "right", (span ? span.max : anchor.x) + hop, e.to, anchor.y);
    }
  }
  for (const bag of columns.values()) {
    const seats = bag.seats.sort((a, b) => a.y - b.y || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
    let last = -Infinity;
    for (const seat of seats) {
      let y = seat.y;
      if (y < last + row) y = last + row;
      last = y;
      const p = pos.get(seat.id)!;
      p.x = bag.x;
      p.y = y;
    }
  }
}

/** Keep each observed link pointing to the right, with a gap a card can sit in. */
function nudgeDownstream(pos: Positions, g: Graph): boolean {
  const board = looseMembers(pos, g);
  let moved = false;
  for (const e of g.edges) {
    const a = pos.get(e.from), b = pos.get(e.to);
    if (!a || !b || e.from === e.to || a.x < b.x) continue;
    // A workspace board stays put. The outside service steps aside so the link still reads left to right.
    if (board.has(e.to) && !board.has(e.from)) a.x = b.x - (NODE_W + 36);
    else if (!board.has(e.to)) b.x = a.x + NODE_W + 36;
    else continue;
    moved = true;
  }
  return moved;
}

/** Push overlapping node boxes apart (a few relaxation passes). */
export function separate(pos: Positions, passes = 40, gap = 24) {
  const ids = [...pos.keys()];
  for (let p = 0; p < passes; p++) {
    let moved = false;
    for (let i = 0; i < ids.length; i++) {
      for (let j = i + 1; j < ids.length; j++) {
        const a = pos.get(ids[i])!, b = pos.get(ids[j])!;
        const ox = NODE_W + gap - Math.abs(a.x - b.x);
        const oy = NODE_H + gap - Math.abs(a.y - b.y);
        if (ox > 0 && oy > 0) {
          moved = true;
          if (ox < oy) { const s = (a.x < b.x ? -ox : ox) / 2; a.x += s; b.x -= s; }
          else { const s = (a.y < b.y ? -oy : oy) / 2; a.y += s; b.y -= s; }
        }
      }
    }
    if (!moved) break;
  }
}

export function layout(g: Graph, mode: LayoutMode, direction: LayerDirection = "LR"): Positions {
  return mode === "force" ? force(g) : layered(g, direction);
}

/** Every node reachable downstream (what `id` depends on) and upstream (what depends on it),
 *  plus the edges on those paths — used for hover highlighting. */
export function related(g: Graph, id: string): { nodes: Set<string>; edges: Set<string> } {
  const nodes = new Set([id]);
  const edges = new Set<string>();
  const down = new Map<string, GraphEdge[]>(), up = new Map<string, GraphEdge[]>();
  for (const edge of g.edges) {
    const outgoing = down.get(edge.from) ?? [];
    outgoing.push(edge);
    down.set(edge.from, outgoing);
    const incoming = up.get(edge.to) ?? [];
    incoming.push(edge);
    up.set(edge.to, incoming);
  }
  const walk = (start: string, adjacency: Map<string, GraphEdge[]>, direction: "from" | "to") => {
    const stack = [start];
    const seen = new Set([start]);
    while (stack.length) {
      const cur = stack.pop()!;
      for (const e of adjacency.get(cur) ?? []) {
        const to = e[direction];
        edges.add(e.id);
        nodes.add(to);
        if (!seen.has(to)) { seen.add(to); stack.push(to); }
      }
    }
  };
  walk(id, down, "to");
  walk(id, up, "from");
  return { nodes, edges };
}

/** Count distinct local peers in one pass, rather than scanning every edge per node. */
export function localLinkCounts(g: Graph | null): Map<string, number> {
  const peers = new Map<string, Set<string>>();
  for (const edge of g?.edges ?? []) {
    if (edge.kind !== "local") continue;
    for (const [from, to] of [[edge.from, edge.to], [edge.to, edge.from]]) {
      const adjacent = peers.get(from) ?? new Set<string>();
      adjacent.add(to);
      peers.set(from, adjacent);
    }
  }
  const counts = new Map<string, number>();
  for (const node of g?.nodes ?? []) for (const port of node.ports) counts.set(port.entry_id, peers.get(node.id)?.size ?? 0);
  return counts;
}

/** Caption under the name: framework / image / role, never repeating the title.
 *  Clients are named for the process, so the caption keeps the project they are attached to. */
export function nodeSubtitle(n: GraphNode): string {
  if (n.kind === "external") return "Internet & remote hosts";
  if (n.kind === "client") {
    const parts = [n.framework?.name, n.project, "client"].filter((s): s is string => !!s && s !== n.label);
    return [...new Set(parts)].join(" · ");
  }
  const parts = [n.framework?.name, n.container?.image ?? null]
    .filter((s): s is string => !!s && s !== n.label);
  if (parts.length) return parts.join(" · ");
  return n.subtitle && n.subtitle !== n.label ? n.subtitle : "";
}

export const dependents = (g: Graph, id: string): GraphNode[] =>
  uniq(g.edges.filter((e) => e.to === id && e.kind === "local").map((e) => e.from)).map((x) => g.nodes.find((n) => n.id === x)!).filter(Boolean);
export const dependencies = (g: Graph, id: string): GraphNode[] =>
  uniq(g.edges.filter((e) => e.from === id).map((e) => e.to)).map((x) => g.nodes.find((n) => n.id === x)!).filter(Boolean);
const uniq = <T,>(xs: T[]) => [...new Set(xs)];

export interface FlowNodeData extends Record<string, unknown> {
  node?: GraphNode;
  cluster?: Cluster;
  count?: number;
  dim: boolean;
  hl: boolean;
  selected: boolean;
  /** Another service on this graph uses the same name, so the port is the way to tell them apart. */
  shared?: boolean;
  /** Top→bottom layout: edges leave the bottom and enter the top. */
  vertical?: boolean;
  /** Agent that started this service, when the overlay is on. */
  agent?: string | null;
}

export interface FlowNode {
  id: string;
  type: "service" | "cluster";
  position: Point;
  data: FlowNodeData;
  parentId?: string;
  width?: number;
  height?: number;
  zIndex?: number;
  selectable?: boolean;
  draggable?: boolean;
  class?: string;
}

export interface FlowEdgeData extends Record<string, unknown> {
  edge: GraphEdge;
  animate: boolean;
  dim: boolean;
  hl: boolean;
}

export interface FlowEdge {
  id: string;
  source: string;
  target: string;
  type: "traffic";
  data: FlowEdgeData;
  markerEnd: { type: "arrowclosed"; width: number; height: number };
  zIndex?: number;
}

export interface FlowOptions {
  focus?: string | null;
  selectedId?: string | null;
  animate?: boolean;
  direction?: LayerDirection;
  hideUnrelated?: boolean;
  collapsed?: ReadonlySet<string>;
  agentOf?: (node: GraphNode) => string | null;
}

/** Convert a laid-out graph to Svelte Flow nodes (cluster groups first, children relative to
 *  their group) and edges. */
export function toFlow(g: Graph, pos: Positions, opts: FlowOptions = {}): { nodes: FlowNode[]; edges: FlowEdge[] } {
  const rel = opts.focus ? related(g, opts.focus) : null;
  const labelCount = new Map<string, number>();
  for (const n of g.nodes) labelCount.set(n.label, (labelCount.get(n.label) ?? 0) + 1);
  const nodes: FlowNode[] = [];
  const origin = new Map<string, Point>();
  for (const c of g.clusters) {
    const members = c.nodes.map((id) => pos.get(id)).filter((p): p is Point => !!p);
    if (!members.length) continue;
    const minX = Math.min(...members.map((p) => p.x)) - NODE_W / 2 - PAD;
    const minY = Math.min(...members.map((p) => p.y)) - NODE_H / 2 - PAD - HEADER;
    const maxX = Math.max(...members.map((p) => p.x)) + NODE_W / 2 + PAD;
    const maxY = Math.max(...members.map((p) => p.y)) + NODE_H / 2 + PAD;
    origin.set(c.id, { x: minX, y: minY });
    const dim = !!rel && !c.nodes.some((id) => rel.nodes.has(id));
    nodes.push({
      id: groupId(c.id),
      type: "cluster",
      position: { x: minX, y: minY },
      width: maxX - minX,
      height: maxY - minY,
      data: { cluster: c, count: members.length, dim, hl: false, selected: false },
      selectable: false,
      draggable: false,
      zIndex: -1,
    });
  }
  for (const n of g.nodes) {
    if (opts.hideUnrelated && rel && !rel.nodes.has(n.id)) continue;
    if (n.cluster && opts.collapsed?.has(n.cluster)) continue;
    const p = pos.get(n.id) ?? { x: 0, y: 0 };
    const o = n.cluster ? origin.get(n.cluster) : undefined;
    nodes.push({
      id: n.id,
      type: "service",
      position: o ? { x: p.x - NODE_W / 2 - o.x, y: p.y - NODE_H / 2 - o.y } : { x: p.x - NODE_W / 2, y: p.y - NODE_H / 2 },
      ...(o ? { parentId: groupId(n.cluster!) } : {}),
      width: NODE_W,
      height: NODE_H,
      data: { node: n, dim: !!rel && !rel.nodes.has(n.id), hl: !!rel && rel.nodes.has(n.id), selected: opts.selectedId === n.id, shared: (labelCount.get(n.label) ?? 0) > 1, vertical: opts.direction === "TB", agent: opts.agentOf?.(n) ?? null },
    });
  }
  const edges: FlowEdge[] = g.edges
    .filter((e) => pos.has(e.from) && pos.has(e.to))
    .filter((e) => !opts.hideUnrelated || !rel || rel.edges.has(e.id))
    .filter((e) => {
      const from = g.nodes.find((n) => n.id === e.from), to = g.nodes.find((n) => n.id === e.to);
      return !(from?.cluster && opts.collapsed?.has(from.cluster)) && !(to?.cluster && opts.collapsed?.has(to.cluster));
    })
    .map((e) => ({
      id: e.id,
      source: e.from,
      target: e.to,
      type: "traffic" as const,
      data: { edge: e, animate: opts.animate ?? true, dim: !!rel && !rel.edges.has(e.id), hl: !!rel && rel.edges.has(e.id) },
      markerEnd: { type: "arrowclosed" as const, width: 16, height: 16 },
      zIndex: 1,
    }));
  return { nodes, edges };
}

/** The service order from a cluster plan summary ("… in dependency order: web → api → db."). */
export function orderFromSummary(summary: string): string[] {
  const m = summary.match(/dependency order: (.*?)\.?$/);
  return m ? m[1].split(" → ").map((s) => s.trim()).filter(Boolean) : [];
}

/** The graph node that owns a port entry. */
export function nodeForEntry(g: Graph | null, entryId: string): GraphNode | null {
  return g?.nodes.find((n) => n.ports.some((p) => p.entry_id === entryId)) ?? null;
}

export interface ClusterSection {
  id: string;
  title: string;
  hint: string;
  items: PortEntry[];
}

/** Group list entries by topology cluster (ungrouped last), for the list's "Cluster" mode. */
export function sectionsByCluster(entries: PortEntry[], g: Graph | null): ClusterSection[] {
  const byEntry = new Map<string, Cluster>();
  for (const c of g?.clusters ?? []) {
    for (const id of c.nodes) {
      const n = g!.nodes.find((x) => x.id === id);
      for (const p of n?.ports ?? []) byEntry.set(p.entry_id, c);
    }
  }
  const sections = new Map<string, ClusterSection>();
  const rest: PortEntry[] = [];
  for (const e of entries) {
    const c = byEntry.get(e.id);
    if (!c) { rest.push(e); continue; }
    const s = sections.get(c.id) ?? { id: c.id, title: c.name, hint: `${CLUSTER_LABEL[c.kind]}${c.detail ? ` · ${c.detail}` : ""}`, items: [] };
    s.items.push(e);
    sections.set(c.id, s);
  }
  const out = [...sections.values()];
  if (rest.length) out.push({ id: "__ungrouped", title: out.length ? "Not in a cluster" : "", hint: "", items: rest });
  return out;
}

/** "1 link" / "6 links": what the Graph view's count badge means. */
export const linksLabel = (n: number): string => `${n} link${n === 1 ? "" : "s"}`;

/** Edge label: ":5432 ×3" or the remote host for outbound edges. */
export function edgeLabel(e: GraphEdge): string {
  if (e.kind === "outbound") {
    const hosts = e.remotes.slice(0, 2).join(", ");
    return `${hosts}${e.remotes.length > 2 ? ` +${e.remotes.length - 2}` : ""}`;
  }
  return `:${e.port}${e.connections > 1 ? ` ×${e.connections}` : ""}`;
}

/** Approximate advance of one mono caption glyph (11 px) and the label's horizontal chrome. */
const LABEL_CH = 6.7;
const LABEL_CHROME = 14;
/** Room kept clear at each end of an edge for the arrowhead and the node border. */
const LABEL_CLEAR = 14;

/**
 * Fits an edge label between the two handles so it never covers a node: on a mostly horizontal
 * edge the label (centred on the midpoint) gets the gap minus the arrow clearance; vertical edges
 * pass beside the nodes, so only the 180 px cap applies. Clipped labels end in "…".
 */
export function fitEdgeLabel(text: string, sx: number, sy: number, tx: number, ty: number): { text: string; clipped: boolean } {
  const dx = Math.abs(tx - sx), dy = Math.abs(ty - sy);
  const room = Math.min(180, dx >= dy ? dx - 2 * LABEL_CLEAR : 180);
  const chars = Math.max(3, Math.floor((room - LABEL_CHROME) / LABEL_CH));
  if (text.length <= chars) return { text, clipped: false };
  return { text: `${text.slice(0, chars - 1).trimEnd()}…`, clipped: true };
}

/** Dots travelling along an edge: more connections → more dots (1–4), faster when busy. */
export function trafficDots(connections: number): { count: number; duration: number } {
  const count = Math.max(1, Math.min(4, Math.ceil(Math.log2(connections + 1))));
  return { count, duration: Math.max(1.4, 3.2 - connections * 0.2) };
}

/** A service card's accessible name: the words on the card in reading order (name, up to three
 *  ports, overflow, subtitle), then facts shown only as icons or figures. */
export function serviceLabel(n: GraphNode, usage: { cpu: string; memory: string } | null): string {
  const ports = n.ports.slice(0, 3).map((p) => `:${p.port}`);
  if (n.ports.length > 3) ports.push(`+${n.ports.length - 3}`);
  const sub = nodeSubtitle(n);
  const shown = [n.label, ...ports, ...(sub ? [sub] : [])].join(" ");
  const facts = [
    n.protected ? "protected" : null,
    n.ports.some((p) => p.exposure === "all_interfaces") ? "reachable from the network" : null,
    usage ? `CPU ${usage.cpu}, memory ${usage.memory}` : null,
  ].filter(Boolean);
  return [shown, ...facts].join(", ");
}
