# shipyard-scheduling

shipyard-scheduling은 Optimization Grand Challenge 2026(OGC 2026)의 조선소 블록 배치와 일정 계획 문제를 푸는 Rust solver다. 각 블록을 어느 작업장(bay)에 어떤 좌표와 방향으로 놓을지, 언제 반입하고 반출할지 정한다. 목표는 반출 지연, 작업장 면적을 고려한 작업량 불균형, 작업장 선호도 손실의 가중합을 최소화하는 것이다.

블록은 여러 층의 다각형으로 이루어진다. 두 블록을 위에서 봤을 때 일부가 겹쳐도 같은 높이의 층끼리 충돌하지 않으면 함께 놓을 수 있다. 다만 한 블록의 윗부분이 다른 블록을 가리면 크레인이 아래쪽 블록을 들어 올릴 수 없다. 따라서 같은 날에도 반입·반출 순서에 따라 배치의 실현 가능성이 달라진다.

[CLI](src/main.rs)는 Rust 라이브러리의 [`yard::solve`](src/lib.rs)를 호출한다. 기본값은 단일 worker다. 네 worker를 쓰면 여러 탐색 설정을 조합한 [portfolio](src/portfolio/)를 병렬로 실행하고 총비용이 가장 작은 해를 반환한다.

## 실행 환경

빌드에는 Rust와 Cargo가 필요하다. 실행할 때는 도형 전처리에 GEOS C 라이브러리를 쓴다. CP-SAT으로 작업장을 재배정하거나 일부 블록을 다시 배치하려면 OR-Tools 공유 라이브러리도 필요하다.

Windows에서는 활성 conda 환경과 사용자 홈의 `anaconda3`에서 DLL을 찾은 뒤 시스템 경로를 확인한다. Shapely와 OR-Tools 패키지에 포함된 DLL도 찾는다. Linux와 macOS에서는 시스템의 공유 라이브러리를 사용한다. 파일을 직접 지정하려면 다음 환경 변수에 절대 경로를 설정한다.

| 환경 변수 | 라이브러리 |
|---|---|
| `YARD_GEOS_LIB` | GEOS C API를 제공하는 `geos_c.dll`, `libgeos_c.so` 등 |
| `YARD_ORTOOLS_LIB` | `SolveCpModelWithParameters`를 제공하는 `ortools.dll`, `libortools.so` 등 |

## 빌드와 실행

저장소 루트에서 PowerShell로 실행한다. 입력은 작업장 목록 `bays`, 블록 목록 `blocks`, 목적함수 가중치 `weights`가 있는 [instance JSON](instances/train/prob_1.json)이다. [훈련 입력](instances/train/)과 [테스트 입력](instances/test/)의 형식은 같다.

```powershell
cargo build --release --locked
.\target\release\yard.exe instances/train/prob_1.json --steps 12 --cpsat off -o target/solution.json
```

위 예제는 단일 worker가 CP-SAT 없이 탐색한 결과를 `target/solution.json`에 쓴다. `-o`를 생략하면 JSON을 표준 출력으로 보낸다.

### 전략 선택

단일 worker는 입력의 면적 수요와 초기 배치의 혼잡도에 따라 [탐색 전략](src/strategies/)을 고른다. 네 worker를 쓸 때는 초기 배치 전에 면적 수요만으로 조합을 고른다. 두 경우 모두 [selector](src/selector.rs)가 선택 기준을 정의한다.

첫 번째 예제에서는 `medium` 전략으로 라그랑주 완화(LR)를 최대 두 라운드 수행하고 남은 예산으로 탐색을 이어 간다. 두 번째 예제에서는 네 worker가 30초의 탐색 예산을 공유한다.

```powershell
.\target\release\yard.exe instances/train/prob_1.json --strategy medium --lr-rounds 2 --steps 12 -o target/medium.json
.\target\release\yard.exe instances/train/prob_22.json --workers 4 --seconds 30 -o target/portfolio.json
```

### CLI 옵션

| 옵션 | 동작 |
|---|---|
| `--workers` | `1`(기본값) 또는 `4` |
| `--strategy` | 단일 worker에서 `light`, `medium`, `heavy` 중 하나를 지정한다. 생략하면 자동으로 선택한다. |
| `--portfolio` | 네 worker에서 `low-demand`, `moderate-demand`, `high-demand`, `very-high-demand` 중 하나를 지정한다. 생략하면 면적 수요에 따라 선택한다. |
| `--seconds` | 탐색 시간 예산을 초 단위로 지정한다. 기본값은 60초다. |
| `--steps` | 시간 대신 worker별 배치·부분 개선 시도 횟수를 제한한다. `--seconds`와 함께 지정할 수 없다. 단일 worker에서 `0`을 지정하면 초기해를 얻는다. |
| `--lr-rounds` | `--strategy medium`을 명시할 때만 쓴다. 예산이 소진되거나 탐색이 정체되면 상한에 도달하기 전에 LR이 끝날 수 있다. |
| `--seed` | 난수 생성의 시작값이다. 기본값은 `0`이다. |
| `--cpsat` | `auto`(기본값)는 OR-Tools 로딩에 실패하면 경고를 결과에 남기고 탐색을 계속한다. `required`는 로딩 실패 시 중단하고 `off`는 로딩을 생략한다. |

## 결과 JSON

| 필드 | 의미 |
|---|---|
| `operations` | 날짜별 작업 목록. 날짜 키를 숫자 순으로 읽고, 같은 날에는 배열에 기록된 순서대로 반출(`EXIT`)과 반입(`ENTRY`)을 처리한다. |
| `score` | 납기 지연 `tardiness`, 작업량 불균형 `imbalance`, 선호도 손실 `preference_loss`와 총비용 `objective`. 총비용이 작을수록 좋다. |
| `demand_ratio`, `portfolio` | 입력의 면적 수요 비율과 선택한 조합. CLI의 `moderate-demand`는 JSON에서 `moderate_demand`로 표기한다. 단일 worker의 `portfolio`는 `null`이다. |
| `workers[winner]` | 최종 해를 낸 worker의 기록. `strategy`, `config.role`, `pressure`에서 전략, 역할, 초기 배치의 혼잡도를 확인한다. |
| `cpsat_available`, `cpsat_warning` | OR-Tools 로딩 여부와 경고. 실제로 수행한 탐색 단계는 각 worker의 `stages`에서 확인한다. |
| `elapsed_seconds` | `solve`가 도형 전처리부터 최종 작업 목록 생성까지 쓴 시간. 입력 파일 읽기와 결과 파일 쓰기는 제외하며 `--seconds`보다 길 수 있다. |

각 worker의 `received`는 다른 worker나 초기 후보 탐색에서 받은 배치로 시작했는지 나타낸다. `lr_rounds`는 수행한 LR 라운드 수, `stages`는 단계별 최선 비용, `best_stage`는 최선 해를 얻은 단계다.
