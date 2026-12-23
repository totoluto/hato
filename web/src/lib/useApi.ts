import {useCallback, useEffect, useState} from 'react';
import {http} from './api';

/** Loads `path` and reloads it when the path changes or `reload()` is called. */
export function useApi<T>(path: string | null) {
	const [state, setState] = useState<{data?: T; error?: unknown; loading: boolean}>({loading: true});
	const [revision, setRevision] = useState(0);
	useEffect(() => {
		if (!path) return;
		let current = true;
		setState((s) => ({...s, loading: true}));
		http.get<T>(path).then(
			(data) => current && setState({data, loading: false}),
			(error) => current && setState((s) => ({data: s.data, error, loading: false})),
		);
		return () => {
			current = false;
		};
	}, [path, revision]);
	const reload = useCallback(() => setRevision((r) => r + 1), []);
	return {...state, reload};
}
