type Option = { id: string; label: string; hint?: string | undefined };
type Props = {
  options: Option[];
  selected?: string | undefined;
  busy?: boolean;
  onPick: (option: Option) => void;
};

/** The table buttons of the QR pop-up. */
export default function PickGrid({ options, selected, busy = false, onPick }: Props) {
  return (
    <div className="grid grid-cols-4 gap-2">
      {options.map((option) => (
        <button
          key={option.id}
          type="button"
          disabled={busy}
          aria-pressed={selected === option.id}
          onClick={() => onPick(option)}
          className={`min-h-[44px] rounded-xl border px-1 py-2 text-[13px] font-semibold transition disabled:opacity-60 ${
            option.label.length > 8 ? 'col-span-2' : ''
          } ${
            selected === option.id
              ? 'border-terracotta bg-terracotta text-white shadow-sm'
              : 'border-[#E6DDD0] bg-white text-[#3B312A] hover:border-terracotta/50'
          }`}
        >
          {option.label}
          {option.hint && <span className="block text-[10px] font-medium">{option.hint}</span>}
        </button>
      ))}
    </div>
  );
}
