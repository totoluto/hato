import {useCallback, useEffect, useState} from 'react';
import {http} from './api';

/** Newest-first list with "Load more": each page asks for rows before the last one's cursor. */
export function usePaged<Row, Page = Row[]>(path: string, rowsOf: (page: Page) => Row[], cursorOf: (row: Row) => number, size = 50) {
	const [rows, setRows] = useState<Row[]>();
	const [page, setPage] = useState<Page>();
	const [more, setMore] = useState(false);
	const [error, setError] = useState<unknown>();
	const [revision, setRevision] = useState(0);

	const load = useCallback(async (before?: number) => {
		const separator = path.includes('?') ? '&' : '?';
		const next = await http.get<Page>(`${path}${separator}limit=${size}${before == null ? '' : `&before=${before}`}`);
		const items = rowsOf(next);
		setPage(next);
		setMore(items.length === size);
		return items;
	}, [path, size, rowsOf]);

	useEffect(() => {
		let current = true;
		load().then((items) => current && (setRows(items), setError(undefined)), (err) => current && setError(err));
		return () => {
			current = false;
		};
	}, [load, revision]);

	return {
		rows,
		page,
		error,
		more,
		reload: () => setRevision((r) => r + 1),
		loadMore: () => rows?.length && load(cursorOf(rows[rows.length - 1])).then((items) => setRows([...rows, ...items]), setError),
	};
}
