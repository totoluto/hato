import {Select, SelectContent, SelectItem, SelectTrigger, SelectValue} from '@/components/ui/select';
import {useApi} from '@/lib/useApi';
import type {App} from '@/lib/types';

const ALL = 'all';

export function AppFilter({value, onChange}: {value: string; onChange: (value: string) => void}) {
	const {data: apps} = useApi<App[]>('/api/apps');
	return (
		<Select value={value || ALL} onValueChange={(v) => onChange(v === ALL ? '' : v)}>
			<SelectTrigger aria-label="App" className="h-8 w-48 bg-card text-xs"><SelectValue /></SelectTrigger>
			<SelectContent>
				<SelectItem value={ALL}>All apps</SelectItem>
				{apps?.map((a) => <SelectItem key={a.id} value={String(a.id)}>{a.name}</SelectItem>)}
			</SelectContent>
		</Select>
	);
}
