import { useMemo, useState, type FormEvent } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { Outlet } from 'react-router-dom';
import { Tablet, UserRound } from 'lucide-react';
import { request, type Door, type PersonName } from '../../api/client';
import { useOutlet } from '../../api/queries';
import { problemText, signIn, useDoor, useDoorChange } from '../../api/staff';
import { useLiveUpdates } from '../../app/live';
import { LANGUAGES, useLanguage, useTexts } from '../../i18n';
import { peopleTexts } from '../../i18n/people';
import { MeContext, type Me } from './me';
import PinPad from './PinPad';
import StaffCard, { Field, INPUT, PinField, PRIMARY } from './StaffCard';

function RegisterDevice({ needsOwner }: { needsOwner: boolean }) {
  const t = useTexts(peopleTexts);
  const [code, setCode] = useState('');
  const [deviceName, setDeviceName] = useState('');
  const [name, setName] = useState('');
  const [pin, setPin] = useState('');
  const register = useDoorChange((body: object) =>
    request('/staff/devices', { method: 'POST', body }),
  );

  function handleSubmit(e: FormEvent) {
    e.preventDefault();
    register.mutate({ code, deviceName, ...(needsOwner && { owner: { name, pin } }) });
  }

  return (
    <StaffCard icon={Tablet} title={t('registerTitle')} hint={t('registerHint')}>
      <form onSubmit={handleSubmit} className="space-y-4">
        <Field label={t('code')} hint={t(needsOwner ? 'codeHintFirst' : 'codeHint')}>
          <input
            type="text"
            required
            autoComplete="off"
            autoCapitalize="characters"
            maxLength={12}
            placeholder="ABCD-2345"
            value={code}
            onChange={(e) => setCode(e.target.value.toUpperCase())}
            className={`${INPUT} font-mono text-[16px] tracking-[0.2em]`}
          />
        </Field>
        <Field label={t('deviceName')}>
          <input
            type="text"
            required
            maxLength={80}
            placeholder={t('deviceNamePlaceholder')}
            value={deviceName}
            onChange={(e) => setDeviceName(e.target.value)}
            className={INPUT}
          />
        </Field>
        {needsOwner && (
          <div className="space-y-3 rounded-2xl border border-line bg-white p-4">
            <p className="text-[12px] font-semibold text-terracotta-dark">{t('ownerTitle')}</p>
            <Field label={t('yourName')}>
              <input
                type="text"
                required
                maxLength={80}
                value={name}
                onChange={(e) => setName(e.target.value)}
                className={INPUT}
              />
            </Field>
            <PinField label={t('choosePin')} value={pin} onChange={setPin} />
          </div>
        )}
        {register.error && (
          <p role="alert" className="text-[12px] font-medium text-[#B42323]">
            {problemText(register.error)}
          </p>
        )}
        <button type="submit" disabled={register.isPending} className={`w-full ${PRIMARY}`}>
          {t('register')}
        </button>
      </form>
    </StaffCard>
  );
}

function ChoosePerson({ people }: { people: PersonName[] }) {
  const t = useTexts(peopleTexts);
  const [person, setPerson] = useState<PersonName | null>(null);
  const enter = useDoorChange(signIn);

  return (
    <StaffCard icon={UserRound} title={t('whoTitle')} hint={t('whoHint')}>
      {person ? (
        <>
          <PinPad
            name={person.name}
            busy={enter.isPending}
            error={enter.error ? problemText(enter.error) : ''}
            onStart={enter.reset}
            onComplete={(pin) => enter.mutate({ staffId: person.id, pin })}
          />
          <button
            type="button"
            onClick={() => {
              enter.reset();
              setPerson(null);
            }}
            className="w-full text-center text-[12px] font-semibold text-muted hover:text-espresso"
          >
            {t('back')}
          </button>
        </>
      ) : (
        <div className="grid grid-cols-2 gap-2">
          {people.map((other) => (
            <button
              key={other.id}
              type="button"
              onClick={() => setPerson(other)}
              className="min-h-[52px] truncate rounded-xl border border-[#E6DDD0] bg-white px-3 text-[13px] font-semibold text-[#3B312A] transition hover:border-terracotta/50"
            >
              {other.name}
            </button>
          ))}
        </div>
      )}
    </StaffCard>
  );
}

const asMe = (door: Door): Me | null =>
  door.signedIn
    ? {
        ...door.signedIn,
        can: (permission) =>
          door.signedIn?.may.includes(permission) === true ||
          door.signedIn?.mayWithApproval.includes(permission) === true,
        people: door.people,
        managers: door.people.filter((person) => person.isManager),
      }
    : null;

/** Every staff screen sits behind this: a registered device, then a PIN. */
export default function StaffGate() {
  const t = useTexts(peopleTexts);
  const { language, choose } = useLanguage();
  const { data: outlet } = useOutlet();
  const { data: door, isError, refetch } = useDoor();
  const me = useMemo(() => (door ? asMe(door) : null), [door]);
  // One stream for all staff screens. It stays on when the tab is hidden, so
  // the chime still rings.
  useLiveUpdates(useQueryClient(), { closeWhenHidden: false, ready: me !== null });

  if (me) {
    return (
      <MeContext.Provider value={me}>
        <Outlet />
      </MeContext.Provider>
    );
  }
  return (
    <div className="flex min-h-screen flex-col items-center justify-center gap-4 bg-[#F6F2EB] p-4 text-espresso">
      {outlet && <h1 className="font-display text-2xl font-semibold">{outlet.name}</h1>}
      {door &&
        (door.deviceName ? (
          <ChoosePerson people={door.people} />
        ) : (
          <RegisterDevice needsOwner={door.needsOwner} />
        ))}
      {!door && isError && (
        <div className="space-y-3 text-center">
          <p className="text-[14px] font-medium">{t('loadFailed')}</p>
          <button type="button" onClick={() => void refetch()} className={PRIMARY}>
            {t('tryAgain')}
          </button>
        </div>
      )}
      <div className="flex gap-1">
        {LANGUAGES.map(({ code, label }) => (
          <button
            key={code}
            type="button"
            lang={code}
            aria-pressed={language === code}
            onClick={() => choose(code)}
            className={`rounded-full px-3 py-1.5 text-[12px] font-semibold ${
              language === code ? 'bg-espresso text-white' : 'text-muted hover:bg-sand'
            }`}
          >
            {label}
          </button>
        ))}
      </div>
    </div>
  );
}
