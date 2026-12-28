"""Opt-in synthetic VoiceBrief validation. Run explicitly, not with pytest.

Usage from repository root with the user's chosen interpreter:
  PYTHONPATH=. python -B tests/manual_luna_validation.py --env-file PATH --out PATH --live
Without --live, it uses an echo mock only. No audio or private source data.
"""
import argparse
import json
import re
from pathlib import Path
from contextlib import nullcontext
from types import SimpleNamespace
from unittest.mock import patch

from dotenv import load_dotenv
from openai import APIError
import voicebrief.gptapi as api
from voicebrief.data import Transcript

MODEL = "gpt-6-luna"
CAP = 15000
INSTRUCTIONS = (
    "Preserve all record IDs, amounts, dates, status, negations, and names. "
    "Keep the original languages; remove verbal fillers, not factual details. "
    "Do not summarize or add facts."
)

TOPICS = [
    ("Elena Ruiz", "Tuesday", "cache", "workers", "invoices"),
    ("Marek Nowak", "Wednesday", "queue", "producers", "orders"),
    ("Anika de Vries", "Thursday", "database", "connections", "bookings"),
    ("Nora Chen", "Friday", "gateway", "routes", "requests"),
    ("Samir Patel", "Monday", "scheduler", "jobs", "reports"),
    ("Lucía Vidal", "Tuesday", "index", "shards", "records"),
    ("Ruben Meijer", "Wednesday", "storage", "volumes", "files"),
    ("Maya Shah", "Thursday", "monitoring", "checks", "events"),
    ("Iris Kowalska", "Friday", "pipeline", "stages", "messages"),
    ("Pablo Torres", "Monday", "registry", "images", "deployments"),
]
def record(i, long=False):
    name, day, component, count, objects = TOPICS[(i-1) % len(TOPICS)]
    old, new, euros = 100+i, 200+i, 1700+7*i
    ident = f"R{i:03d}"
    text = (
        f"{ident}. Um, {name} here. On {day}, we reviewed the {component} service. "
        f"The first count was {old} {count}, sorry, that was the draft. "
        f"The confirmed count is {new} {count}. We did not approve the production rollout. "
        f"The budget remains {euros} EUR, including the test environment. "
        f"Well, the {objects} stay in the existing system until the rollback rehearsal is complete. "
        "Please keep the decision separate from the proposed change; the proposal isn't authorization."
    )
    if i % 3 == 0:
        text += " O sea, no hemos aprobado el paso a producción. La prueba es independiente."
    elif i % 3 == 1:
        text += " Nog niet goedgekeurd; eerst testen, daarna pas beslissen."
    if long:
        text += " We must retain the audit history, confirm the restore actually works, and document who owns the next decision. The dashboard is not evidence that recovery succeeded."
    return text

def record_checks(output, ids):
    checks = []
    matches = list(re.finditer(r"\bR\d{3}\b", output))
    for i in ids:
        tag = f"R{i:03d}"
        sections = [output[m.start():matches[k+1].start() if k+1 < len(matches) else len(output)]
                    for k,m in enumerate(matches) if m.group() == tag]
        segment = " ".join(sections)
        name = TOPICS[(i-1) % len(TOPICS)][0]
        checks.append({
            "id": tag, "id_once": len(sections) == 1,
            "name": name.casefold() in segment.casefold(),
            "confirmed_count": bool(re.search(rf"\b{200+i}\b", segment)),
            "budget": bool(re.search(rf"\b{1700+7*i}\b|\b{str(1700+7*i)[0]},{str(1700+7*i)[1:]}\b", segment)),
            "negation": bool(re.search(r"not (?:yet )?approv|no (?:se )?approv|not (?:been )?authoriz|no hemos aprobado|no approval|not approved|approval (?:has not|was not)", segment, re.I)),
        })
    return checks

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--env-file", type=Path)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--live", action="store_true")
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=False)
    enc = api._get_encoding(MODEL)
    short = "\n\n".join(record(i) for i in range(1,13))
    # Add complete records until there are >4,000 fallback tokens.
    ids = list(range(101,121))
    while len(enc.encode("\n\n".join(record(i, True) for i in ids))) <= 4200:
        ids.append(ids[-1]+1)
    midpoint = len(ids)//2
    pieces = ["\n\n".join(record(i,True) for i in ids[:midpoint]),
              "\n\n".join(record(i,True) for i in ids[midpoint:])]
    oversized = "\n\n".join(pieces)
    assert max(map(lambda s:len(enc.encode(s)),pieces)) < 4000
    assert len(enc.encode(oversized)) > 4000

    result = {"model": MODEL, "fallback_encoding": enc.name, "live_calls": [], "mock": {}, "cases": {}}
    def run_case(label, texts, invoke, live=False):
        inputs = []
        for j, t in enumerate(texts,1):
            p = args.out / f"{label}-raw-{j}.txt"
            p.write_text(t,encoding="utf-8")
            inputs.append(Transcript(t,p))
        with (nullcontext() if live else patch.object(api,"_get_model",return_value=MODEL)), patch.object(api,"_get_client",return_value=SimpleNamespace(chat=SimpleNamespace(completions=SimpleNamespace(create=invoke)))):
            output = api.optimize_transcriptions(inputs,args.out,INSTRUCTIONS)
        assert all(t.text_path.read_text() == t.text for t in inputs)
        assert output.text_path.read_text() == output.text
        return output.text
    for label, inputs in (("mock-oversized-single",[oversized]),("mock-multichunk",pieces)):
        sizes = []
        def echo(**kwargs):
            payload = kwargs["messages"][-1]["content"]
            sizes.append(len(enc.encode(payload)))
            return SimpleNamespace(choices=[SimpleNamespace(message=SimpleNamespace(content=payload),finish_reason="stop")])
        run_case(label,inputs,echo)
        result["mock"][label] = {"request_payload_tokens":sizes, "nonempty_and_bounded":all(0<s<=4000 for s in sizes)}
    (args.out/"results.json").write_text(json.dumps(result,indent=2))
    print("Mock results:", result["mock"], flush=True)
    if not args.live:
        return
    if not args.env_file or not args.env_file.is_file():
        raise SystemExit("Pass the existing environment file explicitly")
    load_dotenv(args.env_file,override=False)
    if api._get_model() != MODEL:
        raise SystemExit("Select GPT-6 Luna explicitly or use the branch default; no request made")
    client = api._get_client().with_options(max_retries=0,timeout=120.0)
    if client.base_url.host != "api.openai.com":
        raise SystemExit("Unexpected API endpoint; no live request made")
    def bounded(**kwargs):
        # Three requests only; local input estimate plus output allowance.
        if len(result["live_calls"]) >= 3:
            raise RuntimeError("Request limit reached")
        messages = kwargs["messages"]
        estimated = sum(len(enc.encode(m["content"])) for m in messages) + 32
        if not messages[-1]["content"].strip() or estimated > 4400:
            raise RuntimeError("Invalid input; not calling API")
        allowance = min(5000, estimated+500)
        consumed = sum(c.get("total",0) for c in result["live_calls"])
        if consumed+estimated+allowance > CAP:
            raise RuntimeError("Token allowance exceeded")
        receipt = {"input_estimate":estimated,"output_cap":allowance}
        result["live_calls"].append(receipt)
        response = client.chat.completions.create(**kwargs,max_completion_tokens=allowance,reasoning_effort="none")
        u = response.usage
        receipt.update({"input":u.prompt_tokens,"output":u.completion_tokens,"total":u.total_tokens,"finish_reason":response.choices[0].finish_reason})
        print("API usage:",receipt,flush=True)
        if response.choices[0].finish_reason != "stop":
            raise RuntimeError("Output incomplete")
        return response
    try:
        for label,texts,expected in (("medium",[short],list(range(1,13))),("oversized-single",[oversized],ids)):
            output=run_case(label,texts,bounded,live=True)
            checks=record_checks(output,expected)
            result["cases"][label]={"records":len(expected),"input_fallback_tokens":sum(len(enc.encode(t)) for t in texts),"checks":checks,"all_checks_pass":all(all(v for k,v in c.items() if k!="id") for c in checks)}
            print(label, "records:",len(expected),"passed:",sum(all(v for k,v in c.items() if k!="id") for c in checks),flush=True)
    except APIError as exc:
        result["error"]={"type":type(exc).__name__,"status":getattr(exc,"status_code",None),"code":getattr(exc,"code",None)}
        raise SystemExit("API call failed; no retry")
    finally:
        (args.out/"results.json").write_text(json.dumps(result,indent=2))
    print("Overall usage:",sum(c.get("total",0) for c in result["live_calls"]),flush=True)

if __name__=="__main__":
    main()
