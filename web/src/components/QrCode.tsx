/** Drawn as SVG rects from the server's 0/1 rows, so no markup string is injected. Dark on white keeps scanners reliable. */
export function QrCode({rows}: {rows: string[]}) {
	const size = rows.length + 4;
	return (
		<svg role="img" aria-label="QR code for your authenticator app" viewBox={`-2 -2 ${size} ${size}`} shapeRendering="crispEdges" className="mx-auto size-44 rounded-md bg-white">
			<g fill="#1a1b26">
				{rows.flatMap((row, y) => [...row].map((cell, x) => (cell === '1' ? <rect key={`${x}-${y}`} x={x} y={y} width={1} height={1} /> : null)))}
			</g>
		</svg>
	);
}
