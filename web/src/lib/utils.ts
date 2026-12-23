import {clsx, type ClassValue} from 'clsx';
import {twMerge} from 'tailwind-merge';

export function cn(...inputs: ClassValue[]) {
	return twMerge(clsx(inputs));
}

const units: [Intl.RelativeTimeFormatUnit, number][] = [['year', 31536000], ['month', 2592000], ['day', 86400], ['hour', 3600], ['minute', 60], ['second', 1]];
const rtf = new Intl.RelativeTimeFormat('en', {numeric: 'auto'});

/** Unix seconds as "3 minutes ago" / "in 2 months". */
export function relativeTime(unix?: number | null, now = Date.now() / 1000) {
	if (unix == null) return '—';
	const diff = unix - now;
	for (const [unit, secs] of units) {
		if (Math.abs(diff) >= secs || unit === 'second') return rtf.format(Math.round(diff / secs), unit);
	}
	return '';
}

export const formatDateTime = (unix?: number | null) => unix == null ? '—' : new Date(unix * 1000).toLocaleString('en-GB', {dateStyle: 'medium', timeStyle: 'short'});

export const formatNumber = (n?: number | null) => n == null ? '—' : new Intl.NumberFormat('en').format(n);

export function formatPercent(part: number, total: number) {
	if (!total) return '—';
	if (!part) return '0%';
	const share = part / total;
	return `${(share * 100).toFixed(share < 0.1 ? 1 : 0)}%`;
}

export function formatBytes(bytes: number) {
	return bytes < 1024 ? `${bytes} B` : `${(bytes / 1024).toFixed(1)} KB`;
}

/** Ticket IDs are 22 characters; 8 are enough to tell them apart on screen. */
export const shortId = (id: string) => id.slice(0, 8);

/** "Firefox on Linux"-style label from a user agent. */
export function deviceLabel(agent?: string | null) {
	if (!agent) return 'Unknown device';
	const browser = /Firefox\//.test(agent) ? 'Firefox' : /Edg\//.test(agent) ? 'Edge' : /Chrome\//.test(agent) ? 'Chrome' : /Safari\//.test(agent) ? 'Safari' : 'Browser';
	const os = /iPhone|iPad/.test(agent) ? 'iOS' : /Android/.test(agent) ? 'Android' : /Mac OS X/.test(agent) ? 'macOS' : /Windows/.test(agent) ? 'Windows' : /Linux/.test(agent) ? 'Linux' : '';
	return os ? `${browser} on ${os}` : browser;
}
