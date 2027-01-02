import { useState, type FormEvent } from 'react';
import { Printer } from 'lucide-react';
import StaffCard, { Field, INPUT, PRIMARY } from '@pos/features/staff/StaffCard';
import { useTexts } from '@pos/i18n';
import { core, useAction } from './core';
import { texts } from './texts';

/** The first screen: which restaurant, and the code that proves it. */
export default function ConnectScreen({ server }: { server: string }) {
  const t = useTexts(texts);
  // It connected before, so this is probably the same restaurant.
  const [address, setAddress] = useState(server.replace('https://', ''));
  const [code, setCode] = useState('');
  const [name, setName] = useState(t('computerDefault'));
  const { isBusy, problem, run } = useAction();

  function handleSubmit(e: FormEvent) {
    e.preventDefault();
    void run(() => core.connect(address, code, name));
  }

  return (
    <div className="flex justify-center px-4 py-8">
      <StaffCard icon={Printer} title={t('connectTitle')} hint={t('connectHint')}>
        <form onSubmit={handleSubmit} className="space-y-4">
          <Field label={t('address')} hint={t('addressHint')}>
            <input
              required
              autoFocus
              autoCapitalize="none"
              spellCheck={false}
              value={address}
              onChange={(e) => setAddress(e.target.value)}
              className={INPUT}
            />
          </Field>
          <Field label={t('code')} hint={t('codeHint')}>
            <input
              required
              maxLength={12}
              autoComplete="off"
              spellCheck={false}
              value={code}
              onChange={(e) => setCode(e.target.value.toUpperCase())}
              className={`${INPUT} text-center font-mono text-2xl font-bold tracking-[0.15em]`}
            />
          </Field>
          <Field label={t('computer')}>
            <input
              required
              maxLength={40}
              value={name}
              onChange={(e) => setName(e.target.value)}
              className={INPUT}
            />
          </Field>
          {problem && (
            <p role="alert" className="text-[13px] font-medium text-[#B42323]">
              {problem}
            </p>
          )}
          <button type="submit" disabled={isBusy} className={`w-full ${PRIMARY}`}>
            {isBusy ? t('connecting') : t('connect')}
          </button>
        </form>
      </StaffCard>
    </div>
  );
}
