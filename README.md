# shipyard-scheduling

shipyard-scheduling은 Optimization Grand Challenge 2026(OGC 2026)의 조선소 블록 배치와 일정 계획 문제를 푸는 Rust solver다. 각 블록을 어느 작업장(bay)에 어떤 좌표와 방향으로 놓을지, 언제 반입하고 반출할지 정한다. 목표는 반출 지연, 작업장 면적을 고려한 작업량 불균형, 작업장 선호도 손실의 가중합을 최소화하는 것이다.

블록은 여러 층의 다각형으로 이루어진다. 두 블록을 위에서 봤을 때 일부가 겹쳐도 같은 높이의 층끼리 충돌하지 않으면 함께 놓을 수 있다. 다만 한 블록의 윗부분이 다른 블록을 가리면 크레인이 아래쪽 블록을 들어 올릴 수 없다. 따라서 같은 날에도 반입·반출 순서에 따라 배치의 실현 가능성이 달라진다.

[CLI](src/main.rs)는 Rust 라이브러리의 [`yard::solve`](src/lib.rs)를 호출한다. 기본값은 단일 worker다. 네 worker의 자동 선택은 여러 탐색 설정을 조합한 portfolio를 병렬로 실행하고 최선 해를 고른다.

## 탐색 방식

[Selector](src/selector.rs)는 납기를 지키기 위해 동시에 점유해야 하는 면적과 초기 배치의 혼잡도를 이용한다.

| 실행 방식 | 자동 선택 | 직접 지정 |
|---|---|---|
| 단일 worker | 면적 수요와 혼잡도에 따라 [전략](src/strategies/)을 고른다. | `--strategy`로 한 worker의 탐색 방침을 지정한다. |
| 네 worker | 초기 배치 전에 면적 수요로 [portfolio](src/portfolio/)를 고른다. | `--portfolio`로 worker 구성, 후보 전달과 최종 개선 방식을 함께 지정한다. |

한 worker와 네 worker 모두 `--strategy expanding`을 지정할 수 있다. 전체 블록의 라그랑주 완화(LR) 계획에서 블록을 추가할 순서를 정한다. 한 묶음씩 순차 삽입하고 지금까지 배치한 블록 전체를 simulated annealing(SA)으로 개선한다. 네 worker는 서로 다른 모서리를 우선해 배치하고 탐색 중 최선 해를 공유한다. 자동 선택에서는 이 전략을 쓰지 않는다.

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

### 전략과 조합 지정

첫 번째 예제는 `medium` 전략으로 LR을 최대 두 라운드 수행한다. 두 번째는 네 worker의 자동 portfolio, 세 번째는 네 worker의 Global LR + 순차 삽입 + SA를 실행한다.

```powershell
.\target\release\yard.exe instances/train/prob_1.json --strategy medium --lr-rounds 2 --steps 12 -o target/medium.json
.\target\release\yard.exe instances/train/prob_22.json --workers 4 --seconds 30 -o target/portfolio.json
.\target\release\yard.exe instances/test/prob_5.json --strategy expanding --horizon-size 20 --workers 4 --plan-seconds 5 --seconds 55 --seed 1 -o target/expanding.json
```

### CLI 옵션

| 옵션 | 동작 |
|---|---|
| `--workers` | `1`(기본값) 또는 `4` |
| `--strategy` | `light`, `medium`, `heavy`는 단일 worker에서 지정한다. `expanding`은 worker 수와 무관하게 지정할 수 있다. |
| `--horizon-size` | `expanding`에서 한 번에 추가할 최대 블록 수다. 양의 정수를 쓰며 기본값은 20이다. |
| `--portfolio` | 네 worker에서 `low-demand`, `moderate-demand`, `high-demand`, `very-high-demand` 중 하나를 지정한다. `--strategy`와 함께 쓸 수 없다. |
| `--seconds` | 탐색 시간 예산을 초 단위로 지정한다. 기본값은 60초다. |
| `--plan-seconds` | `expanding`에서 초기 배치와 LR 계획에 별도 시간 상한을 준다. 이때 `--seconds`는 순차 삽입과 SA에만 쓰며 계획에 남은 시간은 이월하지 않는다. 생략하면 전체 탐색이 `--seconds`를 함께 쓴다. `--steps`와 함께 쓸 수 없다. |
| `--snapshots` | `--features l2o`로 빌드한 `yard`에서 `expanding`의 대규모 재배치 직전 상태를 새 JSON 파일에 기록한다. 같은 instance와 이 파일을 `yard-replay`에 파일 인자와 표준 입력으로 각각 전달한다. |
| `--removal-cost` | 제거 후보 네 집합 중 현재 지연과 선호도 손실의 가중합이 가장 큰 집합을 고른다. |
| `--removal-model <경로>` | JSON 모델을 읽고 네 집합 중 예측 점수가 가장 높은 집합을 고른다. 추론은 Rust에서 실행한다. |
| `--steps` | 시간 대신 worker별 배치·부분 개선 시도 횟수를 제한한다. `expanding`의 SA에서는 묶음 삽입과 이웃 제안을 각각 한 번으로 센다. `--seconds`와 함께 지정할 수 없다. 단일 worker에서 `0`을 지정하면 초기해를 얻는다. |
| `--lr-rounds` | `--strategy medium`을 명시할 때만 쓴다. 예산이 소진되거나 탐색이 정체되면 상한에 도달하기 전에 LR이 끝날 수 있다. |
| `--seed` | 난수 생성의 시작값이다. 기본값은 `0`이다. |
| `--cpsat` | `auto`(기본값)는 OR-Tools 로딩에 실패하면 경고를 결과에 남기고 탐색을 계속한다. `required`는 로딩 실패 시 중단하고 `off`는 로딩을 생략한다. |

`--removal-cost`와 `--removal-model`은 `cargo build --release --locked --features l2o`로 빌드한 `yard`에서 `--strategy expanding`과 함께 쓴다. 둘 중 하나만 지정하고 `--snapshots`와 함께 쓰지 않는다. 생략하면 기본 규칙으로 집합 하나를 뽑는다. 세 방식 모두 같은 규칙으로 재삽입 순서를 정한다.

## 결과 JSON

| 필드 | 의미 |
|---|---|
| `operations` | 날짜별 작업 목록. 날짜 키를 숫자 순으로 읽고, 같은 날에는 배열에 기록된 순서대로 반출(`EXIT`)과 반입(`ENTRY`)을 처리한다. |
| `score` | 납기 지연 `tardiness`, 작업량 불균형 `imbalance`, 선호도 손실 `preference_loss`와 총비용 `objective`. 총비용이 작을수록 좋다. |
| `demand_ratio`, `portfolio` | 입력의 면적 수요 비율과 선택한 조합. CLI의 `moderate-demand`는 JSON에서 `moderate_demand`로 표기한다. 단일 worker와 `expanding`의 `portfolio`는 `null`이다. |
| `workers[].horizons` | `expanding`에서 완료한 단계마다 누적 블록 수, 개선 시도 횟수, 개선 전후 점수를 기록한다. 마지막 단계에 전체 목적함수를 적용한다. |
| `workers[0].admission_order` | `expanding`에서 모든 worker가 공유하는 블록 번호 순서. 계획을 완성하면 기록한다. |
| `workers[0].plan_seconds`, `workers[0].search_seconds` | `--plan-seconds`를 지정했을 때 계획과 후속 탐색에 각각 걸린 시간. |
| `workers[].horizons[].sa` | SA의 시도 수 `iterations`, 연산별 선택 수 `selected`(재구성, 위치 이동, 단일 블록 재삽입, 회전 순), 수락 수 `accepted`, 공유 해를 가져온 횟수 `imports`. `repaired`는 삽입 후 일정 복구, `discarded`는 SA 결과를 버리고 삽입 직후의 배치를 유지한 경우다. |
| `workers[winner]` | 최종 해를 낸 worker의 기록. `strategy`, `config.role`, `pressure`에서 전략, 설정을 요약한 역할 이름, 초기 배치의 혼잡도를 확인한다. |
| `workers[].horizons[].sa.ranked` | `l2o` 빌드에서 네 집합을 비교한 횟수다. `changed_removal`은 첫 후보 외의 후보를 고른 횟수, `differs_from_cost`는 모델과 비용 규칙이 다른 후보를 고른 횟수다. |
| `cpsat_available`, `cpsat_warning` | OR-Tools 로딩 여부와 경고. 단계별 시도 횟수는 각 worker의 `stages`에서 확인한다. |
| `elapsed_seconds` | `solve`가 도형 전처리부터 최종 작업 목록 생성까지 쓴 시간. 입력 파일 읽기와 결과 파일 쓰기는 제외하며 `--seconds`보다 길 수 있다. |

각 worker의 `received`는 다른 worker나 초기 후보 탐색에서 받은 배치로 시작했는지 나타낸다. `lr_rounds`는 완료한 LR 라운드 수, `best_stage`는 최선 해를 얻은 단계다.

`stages`는 단계가 끝날 때까지의 누적 시도 횟수 `step`과 최선 비용 `objective`를 기록한다. 직전 단계와 `step`이 같으면 해당 단계에서 횟수에 포함되는 시도가 없었다. 예산을 이미 소진해도 단계 이름이 남을 수 있다. 최종 개선 단계는 선택된 worker의 기록 뒤에 이어진다.

`expanding`이 모든 블록을 넣기 전에 끝나면 전체 초기해를 반환한다. SA가 만든 최종 해를 선택하면 `workers[winner].best_stage`가 `expanding_sa`다.

## 외부 코드

[SA와 배치 탐색](src/search/annealing/)은 [Tatsuya Ishii의 tishii24/ogc2026](https://github.com/tishii24/ogc2026/tree/c1a7c29a4adf9a2629dffdc791cf356765354f2d)을 바탕으로 한다. 해당 코드의 [MIT 라이선스](src/search/annealing/LICENSE) 전문은 `yard --help`에서도 확인할 수 있다.
