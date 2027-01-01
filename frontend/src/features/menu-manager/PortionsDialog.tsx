import { useState, type FormEvent } from 'react';
import { Hash } from 'lucide-react';
import { request, type Dish } from '../../api/client';
import { problemText, useStaffChange } from '../../api/staff';
import { useTexts } from '../../i18n';
import { kitchenTexts } from '../../i18n/kitchen';
import { Field, INPUT, PLAIN, PRIMARY, StaffDialog } from '../staff/StaffCard';

type Props = { dish: Dish; onNotify: (message: string) => void; onClose: () => void };

/** How many of a dish can still be sold today. */
export default function PortionsDialog({ dish, onNotify, onClose }: Props) {
  const t = useTexts(kitchenTexts);
  const { name } = dish;
  const isCounted = typeof dish.portionsLeft === 'number';
  const [count, setCount] = useState(isCounted ? String(dish.portionsLeft) : '');
  const save = useStaffChange('menu', (left: number | null) =>
    request(`/menu/items/${dish.id}/portions`, { method: 'PUT', body: { left } }),
  );

  const send = (left: number | null) =>
    save.mutate(left, {
      onSuccess: () => {
        onNotify(left === null ? t('portionsCleared', { name }) : t('portionsSaved', { name, count: left }));
        onClose();
      },
    });
  function handleSubmit(e: FormEvent) {
    e.preventDefault();
    send(Number(count));
  }

  return (
    <StaffDialog
      icon={Hash}
      title={t('portionsTitle', { name })}
      hint={t('portionsHint')}
      closeLabel={t('close')}
      onClose={onClose}
    >
      <form onSubmit={handleSubmit} className="space-y-4">
        <Field label={t('portionsNow')}>
          <input
            type="number"
            required
            min="0"
            max="9999"
            value={count}
            onChange={(e) => setCount(e.target.value)}
            className={`${INPUT} text-[18px] font-bold`}
          />
        </Field>
        {save.error && (
          <p role="alert" className="text-[12px] font-medium text-[#B42323]">
            {problemText(save.error)}
          </p>
        )}
        <button type="submit" disabled={save.isPending} className={`w-full ${PRIMARY}`}>
          {t('portionsSave')}
        </button>
        {isCounted && (
          <button
            type="button"
            disabled={save.isPending}
            onClick={() => send(null)}
            className={`w-full ${PLAIN}`}
          >
            {t('portionsClear')}
          </button>
        )}
      </form>
    </StaffDialog>
  );
}
