import { safe } from "@xsocial/common";
import { cva, type VariantProps } from "class-variance-authority";
import { Maximize, Minimize, Pause, PictureInPicture2, Play, Volume2, VolumeX } from "lucide-react";
import {
	type ComponentProps,
	type KeyboardEvent,
	type PointerEvent,
	type ReactNode,
	useEffect,
	useRef,
	useState,
} from "react";

import { Tooltip } from "@/tooltip";

/**
 * Our video player, as Linear's (DESIGN.md §9), the same as xhire's: the video contained in its
 * frame, under a 36px pill of glass 12px in from the sides and the foot.
 *
 *   ( ▶  🔊  00:12 ━━━━━━━━╋─────────────── 03:59  1×  ⧉  ⛶ )
 *
 * Play/pause (k), mute (m, its volume in a glass popover on hover), the time, the seek bar, the
 * length, the speed (< and >), picture in picture (p, where the browser has it) and full window
 * (f). Paused, the controls always show; playing, they fade out once the pointer leaves. Focused,
 * space plays or pauses, ← and → go back and on 5 s, ↑ and ↓ turn the sound up and down.
 */

const SECONDS_PER_MINUTE = 60;

/** The speeds offered, a quarter to twice as fast. */
const SPEEDS: readonly number[] = [0.25, 0.5, 0.75, 1, 1.25, 1.5, 1.75, 2];

/** How far an arrow key moves the seek bar, in seconds. */
const SEEK_STEP_SECONDS = 5;

/** The volume moves in tenths. */
const VOLUME_STEPS = 10;
const VOLUME_STEP = 1 / VOLUME_STEPS;

/** DESIGN.md's ease-out-quad, for the controls' fade. */
const EASE_OUT_QUAD = "ease-[cubic-bezier(.25,.46,.45,.94)]";

/** The glass the pill and the volume popover are drawn on, the same in both themes. */
const GLASS =
	"isolate before:absolute before:inset-0 before:-z-10 before:bg-black/55 before:backdrop-blur-[30px] before:backdrop-saturate-[1.8] after:pointer-events-none after:absolute after:inset-0 after:-z-10 after:bg-white/14";

/** The pill: always in view while paused; while playing, only on hover or focus. */
const controls = cva(
	`absolute inset-x-3 bottom-3 flex h-9 items-center gap-0.5 rounded-pill p-1 transition-opacity duration-[250ms] ${EASE_OUT_QUAD} ${GLASS} before:rounded-pill after:rounded-pill focus-within:opacity-100 group-hover/player:opacity-100`,
	{ variants: { playing: { true: "opacity-0", false: "opacity-100" } } },
);

/** A control: 28px round, its icon white at 75%, lit at 8% on hover. */
const controlButton =
	"grid size-7 shrink-0 cursor-pointer place-items-center rounded-pill text-white/75 transition-colors duration-100 hover:bg-white/8 focus-visible:outline-2 focus-visible:outline-white/55";

/**
 * How the player sits: `framed` in Linear's media frame (a 0.5px edge, 6px corners, a low shadow),
 * the whole video shown; `filling` a cell edge to edge, cropped like an image beside it (a post
 * preview's grid). A container, so narrow controls drop what they can spare (`Spare`).
 */
const player = cva("group/player @container relative size-full overflow-hidden outline-none", {
	variants: {
		look: {
			framed: "rounded-sm border-half border-code-edge bg-raised shadow-whisper",
			filling: "bg-black",
		},
	},
});

/** The video within the player: whole when framed, cropped to fill when filling. */
const footage = cva("size-full", {
	variants: { look: { framed: "object-contain", filling: "object-cover" } },
});

/** The video at `src` filling the player, under its controls. */
export function VideoPlayer({
	src,
	label,
	look = "framed",
}: {
	src: string;
	label: string;
	look?: NonNullable<VariantProps<typeof player>["look"]>;
}) {
	const frame = useRef<HTMLElement>(null);
	const video = useRef<HTMLVideoElement>(null);
	const [playing, setPlaying] = useState(false);
	const [sound, setSound] = useState({ muted: false, volume: 1 });
	const [time, setTime] = useState({ at: 0, length: 0, buffered: 0 });
	const [speed, setSpeed] = useState(1);
	const [full, setFull] = useState(false);

	// The browser leaves full window on Escape too; the button follows it.
	useEffect(() => {
		const follow = () => setFull(document.fullscreenElement === frame.current);
		document.addEventListener("fullscreenchange", follow);
		return () => document.removeEventListener("fullscreenchange", follow);
	}, []);

	function sync() {
		const element = video.current;
		if (!element) return;
		setTime({
			at: element.currentTime,
			length: Number.isFinite(element.duration) ? element.duration : 0,
			buffered: readBuffered(element),
		});
	}

	function toggle() {
		const element = video.current;
		if (!element) return;
		if (element.paused) safe(element.play());
		else element.pause();
	}

	function mute() {
		const element = video.current;
		if (!element) return;
		element.muted = !element.muted;
		setSound({ muted: element.muted, volume: element.volume });
	}

	/** Sets the volume, 0 to 1, unmuting it above 0. */
	function changeVolume(volume: number) {
		const element = video.current;
		if (!element) return;
		element.volume = volume;
		element.muted = volume === 0;
		setSound({ muted: element.muted, volume });
	}

	function seek(at: number) {
		const element = video.current;
		if (!element) return;
		element.currentTime = at;
		sync();
	}

	function changeSpeed(rate: number) {
		const element = video.current;
		if (!element) return;
		element.playbackRate = rate;
		setSpeed(rate);
	}

	async function togglePictureInPicture() {
		const element = video.current;
		if (!element) return;
		if (document.pictureInPictureElement === element) await safe(document.exitPictureInPicture());
		else await safe(element.requestPictureInPicture());
	}

	async function toggleFullWindow() {
		if (document.fullscreenElement === frame.current) await safe(document.exitFullscreen());
		else await safe(Promise.resolve(frame.current?.requestFullscreen()));
	}

	/** The player's keys while it or a control has the focus; a control's own keys are left to it. */
	function onKeyDown(event: KeyboardEvent<HTMLElement>) {
		if (event.metaKey || event.ctrlKey || event.altKey) return;
		if (isOwnedByControl(event.target, event.key)) return;
		const action = readKeyAction(event.key);
		if (action === null) return;
		event.preventDefault();
		if (action === "toggle") toggle();
		if (action === "back") seek(Math.max(time.at - SEEK_STEP_SECONDS, 0));
		if (action === "on") seek(Math.min(time.at + SEEK_STEP_SECONDS, time.length));
		if (action === "louder") changeVolume(stepVolume(shownVolume(sound), 1));
		if (action === "quieter") changeVolume(stepVolume(shownVolume(sound), -1));
		if (action === "mute") mute();
		if (action === "pip") togglePictureInPicture();
		if (action === "full") toggleFullWindow();
		if (action === "faster") changeSpeed(stepSpeed(speed, 1));
		if (action === "slower") changeSpeed(stepSpeed(speed, -1));
	}

	return (
		<section
			ref={frame}
			aria-label={label}
			tabIndex={-1}
			onKeyDown={onKeyDown}
			className={player({ look })}
		>
			<Footage
				ref={video}
				src={src}
				className={footage({ look })}
				onClick={toggle}
				onPlaying={() => setPlaying(true)}
				onPause={() => setPlaying(false)}
				onError={() => setPlaying(false)}
				onTimeUpdate={sync}
				onProgress={sync}
				onLoadedMetadata={sync}
			/>
			<div dir="ltr" className={controls({ playing })}>
				<ControlButton label={playing ? "Pause" : "Play"} keys={["K"]} onClick={toggle}>
					<PlayIcon playing={playing} />
				</ControlButton>
				<Volume sound={sound} onMute={mute} onChange={changeVolume} />
				<Spare>
					<Clock seconds={time.at} />
				</Spare>
				<Track
					orientation="horizontal"
					value={time.at}
					max={time.length}
					buffered={time.buffered}
					label="Seek"
					step={SEEK_STEP_SECONDS}
					valueText={`${clock(time.at)} / ${clock(time.length)}`}
					onChange={seek}
				/>
				<Spare>
					<Clock seconds={time.length} />
					<Speed value={speed} onChange={changeSpeed} />
					<PictureInPicture onToggle={togglePictureInPicture} />
				</Spare>
				<ControlButton
					label={full ? "Exit full window" : "Full window"}
					keys={["F"]}
					onClick={toggleFullWindow}
				>
					<FullIcon full={full} />
				</ControlButton>
			</div>
		</section>
	);
}

type KeyAction =
	| "toggle"
	| "back"
	| "on"
	| "louder"
	| "quieter"
	| "mute"
	| "pip"
	| "full"
	| "faster"
	| "slower";

/** The arrows follow the video's time, left to right in either language. */
function readKeyAction(key: string): KeyAction | null {
	const lower = key.toLowerCase();
	if (key === " " || lower === "k") return "toggle";
	if (key === "ArrowLeft") return "back";
	if (key === "ArrowRight") return "on";
	if (key === "ArrowUp") return "louder";
	if (key === "ArrowDown") return "quieter";
	if (lower === "m") return "mute";
	if (lower === "p") return "pip";
	if (lower === "f") return "full";
	if (key === ">") return "faster";
	if (key === "<") return "slower";
	return null;
}

/** The speed select answers every key; a button its own space and Enter. */
function isOwnedByControl(target: EventTarget, key: string): boolean {
	if (target instanceof HTMLSelectElement) return true;
	return target instanceof HTMLButtonElement && (key === " " || key === "Enter");
}

/** A tenth up or down, held within 0 and 1, rounded so steps never drift: (0.7, -1) → 0.6. */
function stepVolume(volume: number, by: 1 | -1): number {
	return clampRatio((Math.round(volume * VOLUME_STEPS) + by) / VOLUME_STEPS);
}

/** One step up or down SPEEDS, held at its ends: (1, 1) → 1.25; (2, 1) → 2. */
function stepSpeed(speed: number, by: 1 | -1): number {
	const index = SPEEDS.indexOf(speed);
	const next = SPEEDS.at(Math.min(Math.max(index + by, 0), SPEEDS.length - 1));
	if (next === undefined) return speed;
	return next;
}

/** The volume the slider shows: none while muted. */
function shownVolume(sound: { muted: boolean; volume: number }): number {
	if (sound.muted) return 0;
	return sound.volume;
}

/** How far it has loaded, in seconds, from where it plays: playing at 12 s, loaded 0–40 s → 40. */
function readBuffered(element: HTMLVideoElement): number {
	const ranges = Array.from({ length: element.buffered.length }, (_, index) => ({
		start: element.buffered.start(index),
		end: element.buffered.end(index),
	}));
	const current = ranges.find(
		(range) => range.start <= element.currentTime && element.currentTime <= range.end,
	);
	if (current === undefined) return element.currentTime;
	return current.end;
}

/** One of the pill's buttons, named in its tooltip with its key: "Pause [K]". */
function ControlButton({
	label,
	keys,
	onClick,
	children,
}: {
	label: string;
	keys: readonly string[];
	onClick(): void;
	children: ReactNode;
}) {
	return (
		<Tooltip label={label} keys={keys}>
			<button type="button" aria-label={label} onClick={onClick} className={controlButton}>
				{children}
			</button>
		</Tooltip>
	);
}

/** Picture in picture, only where the browser has it (WebKitGTK doesn't). */
function PictureInPicture({ onToggle }: { onToggle(): void }) {
	if (!document.pictureInPictureEnabled) return null;
	return (
		<ControlButton label="Picture in picture" keys={["P"]} onClick={onToggle}>
			<PictureInPicture2 className="size-4" aria-hidden />
		</ControlButton>
	);
}

/** Mute, with the volume in a 32×80px glass popover over it on hover or focus. */
function Volume({
	sound,
	onMute,
	onChange,
}: {
	sound: { muted: boolean; volume: number };
	onMute(): void;
	onChange(volume: number): void;
}) {
	const shown = shownVolume(sound);
	return (
		<div className="group/volume relative">
			<ControlButton label={sound.muted ? "Unmute" : "Mute"} keys={["M"]} onClick={onMute}>
				<SoundIcon muted={sound.muted} />
			</ControlButton>
			<div
				className={`pointer-events-none absolute bottom-full left-1/2 mb-2 flex h-20 w-8 -translate-x-1/2 items-center justify-center opacity-0 transition-opacity duration-[250ms] ${EASE_OUT_QUAD} ${GLASS} before:rounded-sm after:rounded-sm group-focus-within/volume:pointer-events-auto group-focus-within/volume:opacity-100 group-hover/volume:pointer-events-auto group-hover/volume:opacity-100`}
			>
				<Track
					orientation="vertical"
					value={shown}
					max={1}
					label="Volume"
					step={VOLUME_STEP}
					valueText={`${Math.round(shown * 100)}%`}
					onChange={onChange}
				/>
			</div>
		</div>
	);
}

/** Where a pointer is along a track, 0 to 1. */
type Ratio = number;

/**
 * The seek bar or the volume: a 4px round track in white at 16%, loaded at 25%, played at 75%,
 * its head, and on the seek bar a ghost tick where the pointer is. Dragged or clicked, the value
 * moves there; the arrow keys move it `step`, Home and End to its ends.
 */
function Track({
	orientation,
	value,
	max,
	buffered = 0,
	label,
	step,
	valueText,
	onChange,
}: {
	orientation: "horizontal" | "vertical";
	value: number;
	max: number;
	buffered?: number;
	label: string;
	step: number;
	valueText: string;
	onChange(value: number): void;
}) {
	const area = useRef<HTMLDivElement>(null);
	const dragging = useRef(false);
	const [hover, setHover] = useState<Ratio | null>(null);
	const played = toRatio(value, max);

	/** Across from the left, or up from the foot: 25px into 100px → 0.25. */
	function readRatio(event: PointerEvent<HTMLDivElement>): Ratio {
		const box = area.current?.getBoundingClientRect();
		if (!box) return 0;
		if (orientation === "horizontal") return clampRatio((event.clientX - box.left) / box.width);
		return clampRatio((box.bottom - event.clientY) / box.height);
	}

	function onPointerDown(event: PointerEvent<HTMLDivElement>) {
		if (event.button !== 0 || max === 0) return;
		event.currentTarget.setPointerCapture(event.pointerId);
		dragging.current = true;
		onChange(readRatio(event) * max);
	}

	function onPointerMove(event: PointerEvent<HTMLDivElement>) {
		const ratio = readRatio(event);
		setHover(ratio);
		if (dragging.current) onChange(ratio * max);
	}

	function onKeyDown(event: KeyboardEvent<HTMLDivElement>) {
		const next = readKeyValue({ key: event.key, value, max, step });
		if (next === null) return;
		event.preventDefault();
		event.stopPropagation();
		onChange(next);
	}

	return (
		<div
			ref={area}
			role="slider"
			tabIndex={0}
			aria-label={label}
			aria-orientation={orientation}
			aria-valuemin={0}
			aria-valuemax={max}
			aria-valuenow={value}
			aria-valuetext={valueText}
			onPointerDown={onPointerDown}
			onPointerMove={onPointerMove}
			onPointerUp={() => {
				dragging.current = false;
			}}
			onPointerLeave={() => setHover(null)}
			onKeyDown={onKeyDown}
			className={trackArea({ orientation })}
		>
			<div className={trackRail({ orientation })}>
				<Fill orientation={orientation} ratio={toRatio(buffered, max)} shade="buffered" />
				<Fill orientation={orientation} ratio={played} shade="played" />
				<Head orientation={orientation} ratio={played} />
				<Ghost orientation={orientation} ratio={hover} />
			</div>
		</div>
	);
}

const trackArea = cva(
	"relative flex cursor-pointer touch-none items-center justify-center rounded-pill outline-none focus-visible:outline-2 focus-visible:outline-white/55",
	{ variants: { orientation: { horizontal: "h-7 min-w-16 flex-1 px-1", vertical: "h-14 w-4" } } },
);

const trackRail = cva("relative rounded-pill bg-white/16", {
	variants: { orientation: { horizontal: "h-1 w-full", vertical: "h-full w-1" } },
});

const fill = cva("absolute rounded-pill", {
	variants: {
		orientation: { horizontal: "inset-y-0 left-0", vertical: "inset-x-0 bottom-0" },
		shade: { buffered: "bg-white/25", played: "bg-white/75" },
	},
});

function Fill({
	orientation,
	ratio,
	shade,
}: {
	orientation: "horizontal" | "vertical";
	ratio: Ratio;
	shade: "buffered" | "played";
}) {
	const size = `${ratio * 100}%`;
	const style = orientation === "horizontal" ? { width: size } : { height: size };
	return <div className={fill({ orientation, shade })} style={style} />;
}

/** The seek bar's 2×12px playhead in Linear's near-white; the volume's 8px white knob. */
const head = cva("pointer-events-none absolute", {
	variants: {
		orientation: {
			horizontal:
				"top-1/2 h-3 w-0.5 -translate-x-1/2 -translate-y-1/2 rounded-pill bg-[lch(100%_5_286.91)]",
			vertical: "left-1/2 size-2 -translate-x-1/2 translate-y-1/2 rounded-full bg-white",
		},
	},
});

function Head({ orientation, ratio }: { orientation: "horizontal" | "vertical"; ratio: Ratio }) {
	const place = `${ratio * 100}%`;
	const style = orientation === "horizontal" ? { left: place } : { bottom: place };
	return <div className={head({ orientation })} style={style} />;
}

/** The seek bar's 2px tick where the pointer is; none on the volume. */
function Ghost({
	orientation,
	ratio,
}: {
	orientation: "horizontal" | "vertical";
	ratio: Ratio | null;
}) {
	if (orientation === "vertical" || ratio === null) return null;
	return (
		<div
			className="pointer-events-none absolute inset-y-0 w-0.5 -translate-x-1/2 rounded-pill bg-white/70"
			style={{ left: `${ratio * 100}%` }}
		/>
	);
}

/** ArrowRight/Up → value + step; ArrowLeft/Down → value − step; Home → 0; End → max. */
function readKeyValue({
	key,
	value,
	max,
	step,
}: {
	key: string;
	value: number;
	max: number;
	step: number;
}): number | null {
	if (key === "ArrowRight" || key === "ArrowUp") return Math.min(value + step, max);
	if (key === "ArrowLeft" || key === "ArrowDown") return Math.max(value - step, 0);
	if (key === "Home") return 0;
	if (key === "End") return max;
	return null;
}

/** `value` as a share of `max`: (12, 48) → 0.25; (5, 0) → 0. */
function toRatio(value: number, max: number): Ratio {
	if (max <= 0) return 0;
	return clampRatio(value / max);
}

function clampRatio(ratio: number): Ratio {
	return Math.min(Math.max(ratio, 0), 1);
}

/** A time on the pill: 12/500, fixed-width digits, white at 55%. */
function Clock({ seconds }: { seconds: number }) {
	return (
		<span className="shrink-0 px-1 text-button-sm text-white/55 tabular-nums">
			{clock(seconds)}
		</span>
	);
}

/** The speed, a 48px select centred on the pill, glass on hover or focus. */
function Speed({ value, onChange }: { value: number; onChange(rate: number): void }) {
	return (
		<Tooltip label="Playback speed" keys={["<", ">"]}>
			<select
				aria-label="Playback speed"
				value={value}
				onChange={(event) => onChange(Number(event.target.value))}
				className="h-7 w-12 shrink-0 cursor-pointer appearance-none rounded-pill bg-transparent text-center text-button-sm text-white/75 outline-none transition-colors duration-100 [text-align-last:center] hover:bg-white/8 focus-visible:outline-2 focus-visible:outline-white/55"
			>
				{SPEEDS.map((rate) => (
					<SpeedOption key={rate} rate={rate} />
				))}
			</select>
		</Tooltip>
	);
}

function SpeedOption({ rate }: { rate: number }) {
	return <option value={rate}>{rate}×</option>;
}

/** The video itself, contained in the frame. */
function Footage(props: ComponentProps<"video">) {
	return <video playsInline preload="metadata" {...props} />;
}

/**
 * Controls a narrow player spares: under 448px wide (a post preview's cell) it keeps only play,
 * sound, the seek bar and full window, the pill fitting without clipping.
 */
function Spare({ children }: { children: ReactNode }) {
	return <span className="contents @max-md:hidden">{children}</span>;
}

function PlayIcon({ playing }: { playing: boolean }) {
	if (playing) return <Pause className="size-4 fill-current" aria-hidden />;
	return <Play className="size-4 fill-current" aria-hidden />;
}

function FullIcon({ full }: { full: boolean }) {
	if (full) return <Minimize className="size-4" aria-hidden />;
	return <Maximize className="size-4" aria-hidden />;
}

function SoundIcon({ muted }: { muted: boolean }) {
	if (muted) return <VolumeX className="size-4" aria-hidden />;
	return <Volume2 className="size-4" aria-hidden />;
}

/** Seconds as mm:ss: 72.4 → "01:12". */
function clock(seconds: number): string {
	const whole = Math.floor(seconds);
	const minutes = String(Math.floor(whole / SECONDS_PER_MINUTE)).padStart(2, "0");
	const rest = String(whole % SECONDS_PER_MINUTE).padStart(2, "0");
	return `${minutes}:${rest}`;
}
