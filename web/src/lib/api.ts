/** Admin API client. The session cookie goes along automatically; Hato checks `Origin` on writes. */
export class ApiError extends Error {
	status: number;
	code: string;

	constructor(status: number, code: string, message: string) {
		super(message);
		this.status = status;
		this.code = code;
	}
}

let unauthorized = () => {};

/** What happens when a call answers 401 (the app shows the sign-in page). */
export function onUnauthorized(handler: () => void) {
	unauthorized = handler;
}

/** Shows the sign-in page, as after a 401. */
export function showSignIn() {
	unauthorized();
}

const AUTH_PATHS = ['/api/login', '/api/setup', '/api/state'];

export async function api<T = unknown>(path: string, method = 'GET', body?: unknown): Promise<T> {
	const res = await fetch(path, {
		method,
		headers: body === undefined ? {Accept: 'application/json'} : {Accept: 'application/json', 'Content-Type': 'application/json'},
		body: body === undefined ? undefined : JSON.stringify(body),
		credentials: 'same-origin',
	});
	if (!res.ok) {
		const problem = (await res.json().catch(() => ({}))) as {error?: string; message?: string};
		// Only an expired session means "sign in again"; a wrong password on /api/password is a 401 too.
		if (res.status === 401 && problem.error === 'unauthorized' && !AUTH_PATHS.some((p) => path.startsWith(p))) unauthorized();
		const fallback = res.status === 429 ? 'Too many attempts. Wait a few minutes and try again.' : res.statusText || `Request failed (${res.status})`;
		throw new ApiError(res.status, problem.error ?? 'unknown', problem.message ?? fallback);
	}
	if (res.status === 204) return undefined as T;
	const text = await res.text();
	return (text ? JSON.parse(text) : undefined) as T;
}

export const http = {
	get: <T>(path: string) => api<T>(path),
	post: <T>(path: string, body?: unknown) => api<T>(path, 'POST', body ?? {}),
	put: <T>(path: string, body: unknown) => api<T>(path, 'PUT', body),
	patch: <T>(path: string, body: unknown) => api<T>(path, 'PATCH', body),
	del: <T = void>(path: string) => api<T>(path, 'DELETE'),
};

/** A query string without empty values. */
export function qs(params: Record<string, string | number | null | undefined>) {
	const search = new URLSearchParams();
	for (const [k, v] of Object.entries(params)) if (v !== undefined && v !== null && v !== '') search.set(k, String(v));
	const s = search.toString();
	return s ? '?' + s : '';
}
