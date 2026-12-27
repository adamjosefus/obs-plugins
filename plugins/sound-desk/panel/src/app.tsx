import { useState } from "react";
import { CompPanel } from "./comp/comp-panel.tsx";
import { addFilter, enableFilter } from "./desk/connection.ts";
import type { Kind } from "./desk/protocol.ts";
import { useDesk, withDrafts } from "./desk/use-desk.ts";
import { EqPanel } from "./eq/eq-panel.tsx";
import { HIGH_CUT_OFF, LOW_CUT_OFF } from "./eq/response.ts";
import { formatFor } from "./ui/format.ts";
import { textFor } from "./ui/text.ts";

const FLAT = { low_cut: LOW_CUT_OFF, high_cut: HIGH_CUT_OFF, g1: 0, g2: 0, g3: 0 };

export const App = () => {
  const { source, state, meters, online, drafts, selectSource, change } = useDesk();
  const [tab, setTab] = useState<Kind>("eq");
  const czech = state?.czech ?? navigator.language.startsWith("cs");
  const text = textFor(czech);
  const format = formatFor(czech);

  if (!state) return <p className="message">{online ? text.connecting : text.offline}</p>;
  if (state.sources.length === 0) return <p className="message">{online ? text.noSources : text.offline}</p>;

  const { eq, comp } = state;
  const filter = state[tab];

  return (
    <main>
      <header>
        <select aria-label={text.source} value={source} onChange={(event) => selectSource(event.target.value)}>
          {state.sources.map(({ id, name }) => (
            <option key={id} value={id}>
              {name}
            </option>
          ))}
        </select>
        <nav>
          {(["eq", "comp"] as const).map((kind) => (
            <button key={kind} type="button" aria-pressed={tab === kind} onClick={() => setTab(kind)}>
              {text[kind]}
            </button>
          ))}
        </nav>
        {filter && (
          <div className="actions">
            {tab === "comp" && meters.comp && (
              <span className="amount">{format.number(-Math.max(0, meters.comp.reduction), 1)} dB</span>
            )}
            {tab === "eq" && (
              <button type="button" onClick={() => change("eq", FLAT)}>
                {text.reset}
              </button>
            )}
            <button
              type="button"
              className="switch"
              aria-pressed={filter.on}
              onClick={() => enableFilter({ source, kind: tab }, !filter.on)}
            >
              {filter.on ? text.on : text.off}
            </button>
          </div>
        )}
      </header>
      {!online && <p className="notice">{text.offline}</p>}
      {!filter && (
        <div className="message">
          <p>{tab === "eq" ? text.noEq : text.noComp}</p>
          <button type="button" onClick={() => addFilter({ source, kind: tab })}>
            {tab === "eq" ? text.addEq : text.addComp}
          </button>
        </div>
      )}
      {tab === "eq" && eq && (
        <EqPanel
          text={text}
          format={format}
          rate={state.rate}
          on={eq.on}
          params={eq.params}
          values={withDrafts(eq.params, drafts.eq)}
          spectrum={meters.spectrum}
          onChange={(changes) => change("eq", changes)}
        />
      )}
      {tab === "comp" && comp && (
        <CompPanel
          text={text}
          format={format}
          on={comp.on}
          params={comp.params}
          values={withDrafts(comp.params, drafts.comp)}
          meters={meters.comp}
          onChange={(changes) => change("comp", changes)}
        />
      )}
    </main>
  );
};
