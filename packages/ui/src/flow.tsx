import { ResponsiveContainer, Sankey, type SankeyNodeProps, Tooltip } from "recharts";

import { COLORS, type Tone } from "@/tones";

// A block of a Flow chart: what it is, its colour, and the stage (column) it stands in, from 0.
export type FlowNode = { name: string; tone: Tone; stage: number };

// A band of a Flow chart: how many went from one block to another, by their places in `nodes`.
export type FlowLink = { source: number; target: number; value: number };

// How wide a block is: wide enough to hold its name and count, so every label stays inside its
// own column and never runs into the next one's. The stages' titles take the same width, so each
// sits over its column.
const BLOCK = 112;

// A line of a block's label, in its own units (about pixels).
const LINE = 16;

// A flow chart, Recharts' Sankey, drawn as an alluvial chart: stages side by side, each a column
// of wide blocks sized by how many are in them, with bands from the blocks of one stage to the
// next as wide as how many went that way. Recharts lays it out and gives it its tooltip (a
// block's or a band's name and count, on hover) and keyboard reach; drawn here is only each
// block: tinted in its colour, a solid edge on its left, its name and count inside it.
//
//   IMPORTANCE              YOUR ENGAGEMENT          THEIR RESPONSE
//   ┃ High       ══════════ ┃ Comment    ═══════════ ┃ Responded
//   ┃ 3 activities          ┃ 3 activities           ┃ 2 activities
//   ┃ Low        ══════════ ┃ No engagement
//   ┃ 8 activities          ┃ 8 activities
//
// <Flow stages={["Importance", "Your engagement"]} nodes={nodes} links={links} format={count} />
export function Flow({
	label,
	stages,
	nodes,
	links,
	format,
}: {
	label: string;
	stages: readonly string[];
	nodes: readonly FlowNode[];
	links: readonly FlowLink[];
	format: (value: number) => string;
}) {
	return (
		<figure className="flex flex-col gap-3" aria-label={label}>
			<div className="flex justify-between px-1 font-mono text-eyebrow text-mute uppercase">
				{stages.map((stage) => (
					<span key={stage} style={{ width: BLOCK }} className="truncate">
						{stage}
					</span>
				))}
			</div>
			<div className="h-80">
				<ResponsiveContainer width="100%" height="100%">
					<Sankey
						data={{
							nodes: nodes.map((node) => ({ name: node.name })),
							links: links.map((link) => ({ ...link })),
						}}
						// Each stage in its own column, even for blocks no band leaves.
						align="left"
						sort={false}
						nodeWidth={BLOCK}
						nodePadding={28}
						// Room above the top blocks for a thin one's label.
						margin={{ top: LINE + 4, right: 4, bottom: 4, left: 4 }}
						link={{ stroke: "var(--color-mute)", strokeOpacity: 0.2 }}
						node={(props: SankeyNodeProps) => (
							<Block
								props={props}
								node={nodes.at(props.index)}
								last={stages.length - 1}
								format={format}
							/>
						)}
					>
						<Tooltip
							formatter={(value) => format(Number(value))}
							contentStyle={{
								background: "var(--color-canvas-elevated)",
								border: "1px solid var(--color-hairline)",
								borderRadius: 8,
							}}
							itemStyle={{ color: "var(--color-ink)" }}
						/>
					</Sankey>
				</ResponsiveContainer>
			</div>
		</figure>
	);
}

// A block: tinted in its colour with a solid edge on its left, so the ink of its label reads on
// it in light and dark mode alike. The count is Recharts', what flows through the block.
function Block({
	props,
	node,
	last,
	format,
}: {
	props: SankeyNodeProps;
	node: FlowNode | undefined;
	last: number;
	format: (value: number) => string;
}) {
	if (node === undefined) return <g />;
	const { x, y, width, height } = props;
	const color = COLORS[node.tone];
	return (
		<g>
			<rect x={x} y={y} width={width} height={height} rx={3} fill={color} fillOpacity={0.18} />
			<rect x={x} y={y} width={3} height={height} rx={1.5} fill={color} />
			<BlockLabel
				x={x}
				y={y}
				width={width}
				height={height}
				end={node.stage === last}
				name={node.name}
				amount={format(Number(props.payload.value))}
			/>
		</g>
	);
}

// A block's name and count, where they fit: on two lines inside a tall block, on one inside a
// shorter one, and on one just above a block too thin to hold a line, still within its column.
// A line longer than the block runs on past its right side, into the gap before the next column;
// in the last column, which has nothing after it, it ends at the block's right side instead and
// runs back over the gap before it, so the chart's edge never cuts it.
//
// | block's height | label                                         |
// | -------------- | --------------------------------------------- |
// | 40             | "High" over "3 activities", inside            |
// | 24             | "High · 3 activities", inside                 |
// | 4              | "Responded · 14 leads", above the block       |
function BlockLabel({
	x,
	y,
	width,
	height,
	end,
	name,
	amount,
}: {
	x: number;
	y: number;
	width: number;
	height: number;
	end: boolean;
	name: string;
	amount: string;
}) {
	const inside = x + 10;
	const middle = y + height / 2;
	if (height >= 2 * LINE + 6) {
		return (
			<text x={inside} y={middle} className="text-body-sm">
				<tspan x={inside} dy="-0.25em" className="fill-ink">
					{name}
				</tspan>
				<tspan x={inside} dy="1.25em" className="fill-mute">
					{amount}
				</tspan>
			</text>
		);
	}
	const line = `${name} · ${amount}`;
	const anchor = end ? "end" : "start";
	if (height >= LINE + 4) {
		const from = end ? x + width - 6 : inside;
		return (
			<text x={from} y={middle} dy="0.35em" textAnchor={anchor} className="fill-ink text-body-sm">
				{line}
			</text>
		);
	}
	const above = end ? x + width : x;
	return (
		<text x={above} y={y - 5} textAnchor={anchor} className="fill-ink text-body-sm">
			{line}
		</text>
	);
}
