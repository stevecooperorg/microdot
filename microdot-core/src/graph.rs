use crate::command::GraphCommand;
use crate::exporter::{Exporter, NodeHighlight};
use crate::labels::NodeInfo;
use crate::pet::{GetVariableValue, PGraph};
use crate::util::generate_hash;
use crate::{CommandResult, Direction, Id, Label};
use regex::Regex;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::{Display, Formatter};
use std::hash::{Hash, Hasher};
use std::iter::Sum;
use std::ops::{Add, Neg};

const HOUR: i32 = 60;
const DAY: i32 = HOUR * 8;
const MONTH: i32 = DAY * 20;
const YEAR: i32 = DAY * 260;

#[derive(Default)]
pub struct Graph {
    node_high_water: usize,
    edge_high_water: usize,
    nodes: Vec<Node>,
    edges: Vec<Edge>,
    direction: Direction,
    style: crate::NodeStyle,
    current_search: Option<Label>,
    current_node: Option<Id>,
}

impl Display for Graph {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Graph: {} nodes, {} edges",
            self.nodes.len(),
            self.edges.len()
        )
    }
}

pub struct Node {
    id: Id,
    label: Label,
}

impl Node {
    pub fn label(&self) -> &Label {
        &self.label
    }
}

#[derive(Debug, Clone)]
pub enum VariableValue {
    String(String),
    Number(f64),
    Boolean(bool),
    Time(Time),
    Mixed(Vec<VariableValue>),
}

impl VariableValue {
    fn typ(&self) -> VariableType {
        match self {
            VariableValue::String(_) => VariableType::String,
            VariableValue::Number(_) => VariableType::Number,
            VariableValue::Boolean(_) => VariableType::Boolean,
            VariableValue::Time(_) => VariableType::Time,
            VariableValue::Mixed(_) => VariableType::Mixed,
        }
    }
}

// An enum representing the type of variants in MyEnum
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum VariableType {
    String,
    Number,
    Boolean,
    Time,
    Mixed,
}

impl Default for VariableValue {
    fn default() -> Self {
        VariableValue::number(0.0)
    }
}

impl PartialOrd for VariableValue {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for VariableValue {
    fn cmp(&self, other: &Self) -> Ordering {
        use VariableValue::*;
        match (self, other) {
            (String(a), String(b)) => a.cmp(b),
            (Number(a), Number(b)) => a.partial_cmp(b).unwrap_or_else(|| {
                // Total order for NaN: NaN == NaN, NaN > non-NaN
                match (a.is_nan(), b.is_nan()) {
                    (true, true) => Ordering::Equal,
                    (true, false) => Ordering::Greater,
                    (false, true) => Ordering::Less,
                    (false, false) => Ordering::Equal,
                }
            }),
            (Boolean(a), Boolean(b)) => a.cmp(b),
            (Time(a), Time(b)) => a.cmp(b),
            (Mixed(a), Mixed(b)) => a.cmp(b),
            _ => self.typ().cmp(&other.typ()),
        }
    }
}

impl Neg for VariableValue {
    type Output = Self;

    fn neg(self) -> Self::Output {
        match self {
            Self::Number(n) => Self::Number(-n),
            Self::Time(t) => Self::Time(-t),
            _ => Self::String("cannot negate".to_string()),
        }
    }
}

impl VariableValue {
    fn add_mixed_vec(lhs: Vec<Self>, rhs: Vec<Self>) -> Self {
        // we've got a mixed vector, where the types are primitive.
        let all_values: Vec<Self> = {
            let mut all = lhs;
            let mut rhs = rhs;
            all.append(&mut rhs);
            all
        };

        let mut map: HashMap<VariableType, Self> = HashMap::new();

        for value in &all_values {
            let type_key = value.typ();
            map.entry(type_key)
                .and_modify(|v| {
                    *v = v.clone() + value.clone();
                })
                .or_insert_with(|| value.clone());
        }

        match map.len() {
            0 => Self::zero(),
            1 => map.into_iter().next().unwrap().1,
            _ => {
                let mut values: Vec<_> = map.into_values().collect();
                values.sort();
                Self::Mixed(values)
            }
        }
    }
}
impl Add for VariableValue {
    type Output = VariableValue;

    fn add(self, rhs: Self) -> Self::Output {
        match (self.clone(), rhs.clone()) {
            (Self::Number(n1), Self::Number(n2)) => Self::number(n1 + n2),
            (Self::Time(t1), Self::Time(t2)) => Self::time(t1 + t2),
            (Self::String(s1), Self::String(s2)) => Self::string(format!("{}{}", s1, s2)),
            (Self::Boolean(b1), Self::Boolean(b2)) => Self::boolean(b1 || b2),
            (Self::Mixed(v1), Self::Mixed(v2)) => Self::add_mixed_vec(v1, v2),
            (Self::Mixed(v1), _) => Self::add_mixed_vec(v1, vec![rhs]),
            (_, Self::Mixed(v2)) => Self::add_mixed_vec(vec![self], v2),
            (a, b) => Self::add_mixed_vec(vec![a], vec![b]),
        }
    }
}

impl Add<&VariableValue> for VariableValue {
    type Output = VariableValue;

    fn add(self, rhs: &Self) -> Self::Output {
        let self_clone = self.clone();
        let rhs_clone = rhs.clone();
        self_clone + rhs_clone
    }
}

impl Sum for VariableValue {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.reduce(|a, b| a + b)
            .unwrap_or_else(VariableValue::zero)
    }
}

impl Eq for VariableValue {}

impl PartialEq for VariableValue {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (VariableValue::String(s1), VariableValue::String(s2)) => s1 == s2,
            (VariableValue::Number(n1), VariableValue::Number(n2)) => n1 == n2,
            (VariableValue::Boolean(b1), VariableValue::Boolean(b2)) => b1 == b2,
            (VariableValue::Time(t1), VariableValue::Time(t2)) => t1 == t2,
            (VariableValue::Mixed(v1), VariableValue::Mixed(v2)) => v1 == v2,
            _ => false,
        }
    }
}
impl Hash for VariableValue {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self {
            VariableValue::String(s) => s.hash(state),
            VariableValue::Number(n) => n.to_string().hash(state),
            VariableValue::Boolean(b) => b.hash(state),
            VariableValue::Time(t) => t.to_string().hash(state),
            VariableValue::Mixed(v) => {
                for value in v {
                    value.hash(state);
                }
            }
        }
    }
}

impl VariableValue {
    pub fn as_string(&self) -> String {
        match self {
            VariableValue::String(s) => s.clone(),
            VariableValue::Number(n) => n.to_string(),
            VariableValue::Boolean(b) => b.to_string(),
            VariableValue::Time(t) => t.to_string(),
            VariableValue::Mixed(v) => v
                .iter()
                .map(|t| t.as_string())
                .collect::<Vec<_>>()
                .join(" "),
        }
    }

    pub fn infer(value: impl Into<String>) -> Self {
        let value = value.into();
        if value == "true" || value == "false" {
            VariableValue::Boolean(value.parse().unwrap())
        } else if let Ok(n) = value.parse() {
            VariableValue::Number(n)
        } else if let Some(time) = Time::parse(&value) {
            VariableValue::Time(time)
        } else {
            VariableValue::String(value)
        }
    }

    pub fn boolean(value: bool) -> Self {
        VariableValue::Boolean(value)
    }

    pub fn number(value: f64) -> Self {
        VariableValue::Number(value)
    }
    pub fn zero() -> Self {
        VariableValue::Number(0.0f64)
    }

    pub fn string(value: impl Into<String>) -> Self {
        VariableValue::String(value.into())
    }

    pub fn time(value: Time) -> Self {
        VariableValue::Time(value)
    }

    pub fn is_zero(&self) -> bool {
        match self {
            VariableValue::Number(n) => *n == 0.0,
            VariableValue::Time(t) => *t == Time::Minute(0),
            VariableValue::String(_) => false,
            VariableValue::Boolean(_) => false,
            VariableValue::Mixed(_) => false,
        }
    }
}

impl Display for VariableValue {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            VariableValue::String(s) => s.to_string(),
            VariableValue::Number(n) => n.to_string(),
            VariableValue::Boolean(b) => {
                if *b {
                    "true".to_string()
                } else {
                    "false".to_string()
                }
            }
            VariableValue::Time(t) => format!("{}", t),
            VariableValue::Mixed(v) => v
                .iter()
                .map(|v| format!("{}", v))
                .collect::<Vec<_>>()
                .join(", "),
        };
        write!(f, "{}", s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TimeUnit {
    Minute,
    Hour,
    Day,
    Month,
    Year,
}

#[derive(Debug, Clone)]
pub enum Time {
    Minute(i32),
    Hour(i32),
    Day(i32),
    Month(i32),
    Year(i32),
}

impl Neg for Time {
    type Output = Self;

    fn neg(self) -> Self::Output {
        match self {
            Time::Minute(m) => Time::Minute(-m),
            Time::Hour(h) => Time::Hour(-h),
            Time::Day(d) => Time::Day(-d),
            Time::Month(m) => Time::Month(-m),
            Time::Year(y) => Time::Year(-y),
        }
    }
}

impl PartialOrd for Time {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Time {
    fn cmp(&self, other: &Self) -> Ordering {
        self.to_minutes().cmp(&other.to_minutes())
    }
}

impl Add for Time {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        match (self, other) {
            (Time::Minute(a), Time::Minute(b)) => Time::Minute(a + b),
            (Time::Hour(a), Time::Hour(b)) => Time::Hour(a + b),
            (Time::Day(a), Time::Day(b)) => Time::Day(a + b),
            (Time::Month(a), Time::Month(b)) => Time::Month(a + b),
            (Time::Year(a), Time::Year(b)) => Time::Year(a + b),
            (a, b) => Time::Minute(a.to_minutes() + b.to_minutes()),
        }
    }
}

impl PartialEq for Time {
    fn eq(&self, other: &Self) -> bool {
        self.to_minutes() == other.to_minutes()
    }
}

impl Eq for Time {}

impl Display for Time {
    fn fmt(&self, f: &mut Formatter) -> std::fmt::Result {
        // Avoid eagerly promoting an explicitly specified unit (e.g. `20d`) into
        // larger units like `1 month`. For minute-based / mixed-unit totals, cap
        // automatic roll-up at days so sub-day arithmetic stays readable without
        // aggressively jumping to months or years.
        let max_unit = match self {
            Time::Minute(_) => TimeUnit::Day,
            Time::Hour(_) => TimeUnit::Hour,
            Time::Day(_) => TimeUnit::Day,
            Time::Month(_) => TimeUnit::Month,
            Time::Year(_) => TimeUnit::Year,
        };
        write!(f, "{}", self.format_with_max_unit(max_unit))
    }
}

impl Time {
    pub fn unit(&self) -> TimeUnit {
        match self {
            Time::Minute(_) => TimeUnit::Minute,
            Time::Hour(_) => TimeUnit::Hour,
            Time::Day(_) => TimeUnit::Day,
            Time::Month(_) => TimeUnit::Month,
            Time::Year(_) => TimeUnit::Year,
        }
    }

    pub fn format_with_max_unit(&self, max_unit: TimeUnit) -> String {
        let total_minutes = self.to_minutes();
        let negative = total_minutes < 0;
        let mut remaining = total_minutes.abs();

        let years = if max_unit >= TimeUnit::Year {
            let v = remaining / YEAR;
            remaining -= v * YEAR;
            v
        } else {
            0
        };
        let months = if max_unit >= TimeUnit::Month {
            let v = remaining / MONTH;
            remaining -= v * MONTH;
            v
        } else {
            0
        };
        let days = if max_unit >= TimeUnit::Day {
            let v = remaining / DAY;
            remaining -= v * DAY;
            v
        } else {
            0
        };
        let hours = if max_unit >= TimeUnit::Hour {
            let v = remaining / HOUR;
            remaining -= v * HOUR;
            v
        } else {
            0
        };

        let mut result = vec![];
        if years > 0 {
            result.push(format!(
                "{} year{}",
                years,
                if years == 1 { "" } else { "s" }
            ));
        }
        if months > 0 {
            result.push(format!(
                "{} month{}",
                months,
                if months == 1 { "" } else { "s" }
            ));
        }
        if days > 0 {
            result.push(format!("{} day{}", days, if days == 1 { "" } else { "s" }));
        }
        if hours > 0 {
            result.push(format!(
                "{} hour{}",
                hours,
                if hours == 1 { "" } else { "s" }
            ));
        }
        if remaining > 0 {
            result.push(format!(
                "{} minute{}",
                remaining,
                if remaining == 1 { "" } else { "s" }
            ));
        }

        let formatted = result.join(" ");
        if negative && !formatted.is_empty() {
            format!("-{}", formatted)
        } else {
            formatted
        }
    }

    pub fn to_minutes(&self) -> i32 {
        match self {
            Time::Minute(m) => *m,
            Time::Hour(h) => h * HOUR,
            Time::Day(d) => d * DAY,
            Time::Month(m) => m * MONTH,
            Time::Year(y) => y * YEAR,
        }
    }

    pub fn parse(input: &str) -> Option<Self> {
        let rx = Regex::new(r"(\d+)\s*(m|h|d|M|y)").expect("not a regex");
        if let Some(caps) = rx.captures(input) {
            let value = caps.get(1).unwrap().as_str().parse().unwrap();
            let unit = caps.get(2).unwrap().as_str();
            match unit {
                "m" => Some(Time::Minute(value)),
                "h" => Some(Time::Hour(value)),
                "d" => Some(Time::Day(value)),
                "M" => Some(Time::Month(value)),
                "y" => Some(Time::Year(value)),
                _ => None,
            }
        } else {
            None
        }
    }
}

#[derive(Debug, PartialEq, Eq, Hash, Clone)]
pub struct Variable {
    pub name: String,
    pub value: VariableValue,
}

impl Display for Variable {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}={}", self.name, self.value)
    }
}

impl Variable {
    pub fn new(name: impl Into<String>, value: VariableValue) -> Self {
        Variable {
            name: name.into(),
            value,
        }
    }
    pub fn boolean(name: impl Into<String>, value: bool) -> Self {
        Variable {
            name: name.into(),
            value: VariableValue::Boolean(value),
        }
    }

    pub fn variable_rx() -> Regex {
        Regex::new("\\$([A-Za-z][A-Za-z0-9_-]*)=(\\S+)").expect("not a regex")
    }

    pub fn parse(input: &str) -> Option<Self> {
        let rx = Variable::variable_rx();
        if let Some(caps) = rx.captures(input) {
            let name = caps.get(1).unwrap().as_str();
            let value = caps.get(2).unwrap().as_str();
            let value = VariableValue::infer(value);
            Some(Variable::new(name, value))
        } else {
            None
        }
    }

    pub fn hash(&self) -> usize {
        generate_hash(&format!("{}", self))
    }
}

struct Edge {
    id: Id,
    from: Id,
    to: Id,
}

impl Graph {
    pub fn new() -> Self {
        Graph::default()
    }

    pub fn current_node(&self) -> Option<&Id> {
        self.current_node.as_ref()
    }

    pub fn current_search(&self) -> Option<&Label> {
        self.current_search.as_ref()
    }

    pub fn style(&self) -> crate::NodeStyle {
        self.style
    }

    pub fn set_style(&mut self, style: crate::NodeStyle) {
        self.style = style;
    }

    pub fn direction(&self) -> Direction {
        self.direction
    }

    /// Snapshot of all nodes as `(id, label)` in insertion order.
    pub fn node_snapshots(&self) -> Vec<(Id, Label)> {
        self.nodes
            .iter()
            .map(|n| (n.id.clone(), n.label.clone()))
            .collect()
    }

    /// Snapshot of all edges as `(id, from, to)` in insertion order.
    pub fn edge_snapshots(&self) -> Vec<(Id, Id, Id)> {
        self.edges
            .iter()
            .map(|e| (e.id.clone(), e.from.clone(), e.to.clone()))
            .collect()
    }

    /// Edges that touch `id` (as from or to), as `(id, from, to)`.
    pub fn edges_incident_to(&self, id: &Id) -> Vec<(Id, Id, Id)> {
        self.edges
            .iter()
            .filter(|e| &e.from == id || &e.to == id)
            .map(|e| (e.id.clone(), e.from.clone(), e.to.clone()))
            .collect()
    }

    pub fn node_matches_search(&self, id: &Id) -> bool {
        self.find_node_idx(id)
            .and_then(|idx| self.nodes.get(idx))
            .map(|n| self.node_matches_current_search(n))
            .unwrap_or(false)
    }

    fn next_node_id(&mut self) -> Id {
        let id = format!("n{}", self.node_high_water);

        self.node_high_water += 1;

        Id::new(id)
    }

    fn next_edge_id(&mut self) -> Id {
        let id = format!("e{}", self.edge_high_water);

        self.edge_high_water += 1;

        Id::new(id)
    }

    fn find_edge_idx(&self, id: &Id) -> Option<usize> {
        self.edges
            .iter()
            .enumerate()
            .find(|(_, e)| &e.id == id)
            .map(|(idx, _)| idx)
    }

    fn find_node_idx(&self, id: &Id) -> Option<usize> {
        self.nodes
            .iter()
            .enumerate()
            .find(|(_, e)| &e.id == id)
            .map(|(idx, _)| idx)
    }

    /// Order nodes by distance from a source, treating each cycle as one group.
    pub fn ordered_nodes(&self) -> Vec<&Node> {
        let graph = self.to_petgraph().graph;
        let mut depths = vec![None::<usize>; self.nodes.len()];
        let mut groups = Vec::new();

        // Kosaraju returns strongly connected components in reverse topological order.
        for mut group in petgraph::algo::kosaraju_scc(&graph).into_iter().rev() {
            let depth = group
                .iter()
                .flat_map(|&node| graph.neighbors_directed(node, petgraph::Incoming))
                .filter_map(|parent| depths[parent.index()])
                .map(|depth| depth + 1)
                .max()
                .unwrap_or(0);
            for node in &group {
                depths[node.index()] = Some(depth);
            }
            group.sort_unstable();
            groups.push((depth, group));
        }

        // Petgraph indices follow insertion order, giving ties a stable order.
        groups.sort_unstable_by_key(|(depth, group)| (*depth, group[0]));
        groups
            .into_iter()
            .flat_map(|(_, group)| group)
            .map(|index| &self.nodes[index.index()])
            .collect()
    }

    pub fn to_petgraph(&self) -> PGraph {
        let mut graph: PGraph = PGraph::new();
        let mut indexes = BTreeMap::new();
        for node in &self.nodes {
            let id = graph.add_node(node.id.clone());

            indexes.insert(node.id.clone(), id);
        }

        for edge in &self.edges {
            let from = *indexes.get(&edge.from).unwrap();
            let to = *indexes.get(&edge.to).unwrap();

            graph.add_edge(from, to);
        }

        graph
    }

    pub fn node_weights(
        &self,
        get_weights: impl GetVariableValue<Node>,
    ) -> BTreeMap<Id, Option<VariableValue>> {
        self.nodes
            .iter()
            .map(|node| {
                let value = get_weights.get_weight(node);
                (node.id.clone(), value)
            })
            .collect()
    }

    pub fn export<X: Exporter>(&self, exporter: &mut X) {
        exporter.set_direction(self.direction);

        for node in &self.nodes {
            let highlight = if self.node_matches_current_search(node) {
                NodeHighlight::SearchResult
            } else if self.current_node == Some(node.id.clone()) {
                NodeHighlight::CurrentNode
            } else {
                NodeHighlight::Normal
            };

            exporter.add_node(&node.id, &node.label, highlight);
        }

        for edge in &self.edges {
            exporter.add_edge(&edge.id, &edge.from, &edge.to);
        }
    }

    pub fn apply_command(&mut self, command: GraphCommand) -> CommandResult {
        match command {
            GraphCommand::DeleteNode { id, keep_edges } => self.delete_node(&id, keep_edges),
            GraphCommand::ExpandEdge { id, label } => self.expand_edge(&id, &label),
            GraphCommand::InsertAfterNode { id, label } => self.inject_after_node(&id, &label),
            GraphCommand::InsertBeforeNode { id, label } => self.inject_before_node(&id, &label),
            GraphCommand::InsertNode { label } => self.insert_node(label).1,
            GraphCommand::LinkEdge { from, to } => self.link_edge(&from, &to),
            GraphCommand::RenameNode { id, label } => self.rename_node(&id, label),
            GraphCommand::SelectNode { id } => self.select_node(&id),
            GraphCommand::SetDirection { direction } => self.set_direction(direction),
            GraphCommand::UnlinkEdge { id } => self.unlink_edge(&id),
        }
    }

    fn node_matches_current_search(&self, n: &Node) -> bool {
        match self.current_search.as_ref() {
            Some(current_search) => n.label.0.contains(&current_search.0),
            None => false,
        }
    }

    pub fn find_node_label(&self, id: &Id) -> Option<Label> {
        if let Some(idx) = self.find_node_idx(id) {
            if let Some(node) = self.nodes.get(idx) {
                return Some(node.label.clone());
            }
        }

        None
    }

    pub fn find_node_variable_value(&self, id: &Id, variable_name: &str) -> Option<VariableValue> {
        let label = self.find_node_label(id)?;
        let NodeInfo {
            label: _,
            tags: _,
            variables,
            subgraph: _,
        } = NodeInfo::parse(&label);
        variables
            .get(variable_name)
            .map(|value| value.value.clone())
    }

    pub fn highlight_search_results(&mut self, sub_label: Label) -> CommandResult {
        self.current_search = Some(sub_label.clone());

        let mut matches: Vec<_> = self
            .nodes
            .iter()
            .filter(|n| self.node_matches_current_search(n))
            .collect();

        matches.sort_by_key(|n| &n.id.0);

        let search_lines: Vec<_> = matches
            .iter()
            .map(|n| format!("{}: {}", n.id, n.label))
            .collect();

        let msg = format!(
            "Search results for: {},\n{}\n",
            sub_label.0,
            search_lines.join("\n")
        );

        CommandResult::new(msg)
    }

    pub fn set_direction(&mut self, direction: Direction) -> CommandResult {
        self.direction = direction;
        CommandResult::new(format!(
            "Direction changed to {}",
            direction.to_string()
        ))
    }

    fn unlink_edge(&mut self, id: &Id) -> CommandResult {
        match self.find_edge_idx(id) {
            Some(idx) => {
                self.edges.remove(idx);

                CommandResult::new(format!("edge {} removed", id))
            }
            None => CommandResult::new(format!("edge {} not found", id)),
        }
    }

    fn rename_node(&mut self, id: &Id, label: Label) -> CommandResult {
        if let Some(idx) = self.find_node_idx(id) {
            self.current_node = Some(id.clone());

            if let Some(node) = self.nodes.get_mut(idx) {
                node.label = label.clone();

                CommandResult::new(format!("Node {} renamed to '{}'", id, label))
            } else {
                CommandResult::new(format!("Could not find node at index {}", idx))
            }
        } else {
            CommandResult::new(format!("Could not find node {}", id))
        }
    }

    pub fn insert_node(&mut self, label: Label) -> (Id, CommandResult) {
        let id = self.next_node_id();

        let node = Node {
            id: id.clone(),
            label: label.clone(),
        };

        self.nodes.push(node);
        self.current_node = Some(id.clone());

        (
            id.clone(),
            CommandResult::new(format!("inserted node {}: '{}'", id, label)),
        )
    }

    pub fn select_node(&mut self, id: &Id) -> CommandResult {
        if self.find_node_idx(id).is_none() {
            return CommandResult::new(format!("node {} not found", id));
        }

        self.current_node = Some(id.clone());
        CommandResult::new(format!("node {} selected", id))
    }

    pub fn inject_after_node(&mut self, from: &Id, label: &Label) -> CommandResult {
        if self.find_node_idx(from).is_none() {
            return CommandResult::new(format!("source node {} not found", from));
        }

        let (id, _) = self.insert_node(label.clone());

        self.link_edge(from, &id);
        self.current_node = Some(id.clone());

        CommandResult::new(format!("inserted node {}: '{}' after {}", id, label, from))
    }

    pub fn inject_before_node(&mut self, to: &Id, label: &Label) -> CommandResult {
        if self.find_node_idx(to).is_none() {
            return CommandResult::new(format!("target node {} not found", to));
        }

        let (id, _) = self.insert_node(label.clone());

        self.link_edge(&id, to);
        self.current_node = Some(id.clone());

        CommandResult::new(format!("inserted node {}: '{}' before {}", id, label, to))
    }

    pub fn expand_edge(&mut self, edge_id: &Id, label: &Label) -> CommandResult {
        let (from, to) = match self.find_edge_idx(edge_id) {
            Some(idx) => {
                let edge = &self.edges[idx];
                (edge.from.clone(), edge.to.clone())
            }
            None => return CommandResult::new(format!("edge {} not found", edge_id)),
        };

        self.unlink_edge(edge_id);
        let (new_id, _) = self.insert_node(label.clone());
        self.link_edge(&from, &new_id);
        self.link_edge(&new_id, &to);
        self.current_node = Some(new_id.clone());
        CommandResult::new(format!(
            "injected {}: '{}' between {} and {}",
            new_id, label, from, to
        ))
    }

    pub fn link_edge(&mut self, from: &Id, to: &Id) -> CommandResult {
        if self.find_node_idx(from).is_none() {
            return CommandResult::new(format!("source node {} not found", from));
        }

        if self.find_node_idx(to).is_none() {
            return CommandResult::new(format!("target node {} not found", to));
        }

        // we know both exist; create the edge
        let id = self.next_edge_id();

        let edge = Edge {
            id: id.clone(),
            from: from.clone(),
            to: to.clone(),
        };

        self.edges.push(edge);

        CommandResult::new(format!("Added edge {} from {} to {}", id, from, to))
    }

    fn delete_node(&mut self, id: &Id, keep_connected: bool) -> CommandResult {
        match self.find_node_idx(id) {
            Some(idx) => {
                // delete all edges to or from this node
                let mut edges_touching: BTreeSet<Id> = Default::default();

                let mut from_nodes: BTreeSet<Id> = Default::default();
                let mut to_nodes: BTreeSet<Id> = Default::default();

                for edge in &self.edges {
                    if &edge.from == id || &edge.to == id {
                        edges_touching.insert(edge.id.clone());
                        from_nodes.insert(edge.from.clone());
                        to_nodes.insert(edge.to.clone());
                    }
                }

                for delete in &edges_touching {
                    if let Some(idx) = self.find_edge_idx(delete) {
                        self.edges.remove(idx);
                    }
                }

                self.nodes.remove(idx);

                if self.current_node == Some(id.clone()) {
                    self.current_node = None;
                }

                if keep_connected {
                    for from in &from_nodes {
                        for to in &to_nodes {
                            self.link_edge(from, to);
                        }
                    }
                }

                CommandResult::new(format!("node {} removed", id))
            }
            None => CommandResult::new(format!("node {} not found", id)),
        }
    }

    pub fn sources(&self) -> Vec<Id> {
        // find nodes with no incoming edges
        let mut node_ids = self.nodes.iter().map(|n| &n.id).collect::<BTreeSet<_>>();
        let port_ids = self.edges.iter().map(|e| &e.to).collect::<BTreeSet<_>>();
        // find the difference
        for edge in &port_ids {
            node_ids.remove(edge);
        }
        node_ids.into_iter().cloned().collect()
    }

    pub fn sinks(&self) -> Vec<Id> {
        // find nodes with no incoming edges
        let mut node_ids = self.nodes.iter().map(|n| &n.id).collect::<BTreeSet<_>>();
        let port_ids = self.edges.iter().map(|e| &e.from).collect::<BTreeSet<_>>();
        // find the difference
        for edge in &port_ids {
            node_ids.remove(edge);
        }
        node_ids.into_iter().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn can_insert_a_node() {
        let mut graph = Graph::new();
        let (id, _) = graph.insert_node(Label::new("a node label"));

        assert_eq!(graph.nodes.len(), 1);

        assert_eq!(graph.current_node, Some(id))
    }

    #[test]
    fn can_select_a_node() {
        let mut graph = Graph::new();
        let (id1, _) = graph.insert_node(Label::new("first node"));
        let (id2, _) = graph.insert_node(Label::new("second node"));

        assert_eq!(graph.current_node, Some(id2));
        graph.select_node(&id1);
        assert_eq!(graph.current_node, Some(id1));
    }

    #[test]
    fn can_delete_a_node() {
        let mut graph = Graph::new();
        let (id1, _) = graph.insert_node(Label::new("first node"));
        let (id2, _) = graph.insert_node(Label::new("second node"));
        let (id3, _) = graph.insert_node(Label::new("third node"));

        let _e12 = graph.link_edge(&id1, &id2);
        let _e23 = graph.link_edge(&id2, &id3);

        // delete the middle node - should delete the edges too
        graph.delete_node(&id2, false);

        assert_eq!(graph.nodes.len(), 2);
        assert_eq!(graph.edges.len(), 0);
    }

    #[test]
    fn can_delete_a_node_but_keep_edges() {
        let mut graph = Graph::new();
        let (id1, _) = graph.insert_node(Label::new("first node"));
        let (id2, _) = graph.insert_node(Label::new("second node"));
        let (id3, _) = graph.insert_node(Label::new("third node"));

        let _e12 = graph.link_edge(&id1, &id2);
        let _e23 = graph.link_edge(&id2, &id3);

        // delete the middle node - should delete the edges too
        graph.delete_node(&id2, true);

        assert_eq!(graph.nodes.len(), 2);
        assert_eq!(graph.edges.len(), 1);
    }
}

#[cfg(test)]
mod time_tests {
    use super::*;

    #[test]
    fn can_parse_time() {
        let time = Time::parse("1m").unwrap();
        assert_eq!(time, Time::Minute(1));

        let time = Time::parse("1h").unwrap();
        assert_eq!(time, Time::Hour(1));

        let time = Time::parse("1d").unwrap();
        assert_eq!(time, Time::Day(1));

        let time = Time::parse("1M").unwrap();
        assert_eq!(time, Time::Month(1));

        let time = Time::parse("1y").unwrap();
        assert_eq!(time, Time::Year(1));
    }

    #[test]
    fn it_can_convert_time_to_minutes() {
        let time = Time::Minute(1);
        assert_eq!(time.to_minutes(), 1);

        let time = Time::Hour(1);
        assert_eq!(time.to_minutes(), HOUR);

        // eight hour days
        let time = Time::Day(1);
        assert_eq!(time.to_minutes(), DAY);

        //20 working days
        let time = Time::Month(1);
        assert_eq!(time.to_minutes(), DAY * 20);

        // 260 working days of eight hours
        let time = Time::Year(1);
        assert_eq!(time.to_minutes(), DAY * 260);
    }

    #[test]
    fn it_can_print() {
        let time = Time::Minute(1);
        assert_eq!(format!("{}", time), "1 minute");

        let time = Time::Minute(2);
        assert_eq!(format!("{}", time), "2 minutes");

        let time = Time::Hour(1);
        assert_eq!(format!("{}", time), "1 hour");

        let time = Time::Hour(2);
        assert_eq!(format!("{}", time), "2 hours");

        let time = Time::Day(1);
        assert_eq!(format!("{}", time), "1 day");

        let time = Time::Day(2);
        assert_eq!(format!("{}", time), "2 days");

        let time = Time::Month(1);
        assert_eq!(format!("{}", time), "1 month");

        let time = Time::Month(2);
        assert_eq!(format!("{}", time), "2 months");

        let time = Time::Year(1);
        assert_eq!(format!("{}", time), "1 year");

        let time = Time::Year(2);
        assert_eq!(format!("{}", time), "2 years");

        let time = Time::Minute(60 * 9 + 15);
        assert_eq!(format!("{}", time), "1 day 1 hour 15 minutes");

        let time = Time::Day(1) + Time::Hour(1) + Time::Minute(15);
        assert_eq!(format!("{}", time), "1 day 1 hour 15 minutes");
    }

    #[test]
    fn it_does_not_over_eagerly_round_days_to_months() {
        let var = Variable::parse("$elapsed=20d").unwrap();
        assert_eq!(format!("{}", var), "elapsed=20 days");

        let time = Time::Day(20);
        assert_eq!(format!("{}", time), "20 days");
        assert_eq!(time.format_with_max_unit(TimeUnit::Month), "1 month");
        assert_eq!(time.format_with_max_unit(TimeUnit::Hour), "160 hours");

        let summed_days = Time::Day(12) + Time::Day(8);
        assert_eq!(format!("{}", summed_days), "20 days");

        let explicit_hours = Time::Hour(16);
        assert_eq!(format!("{}", explicit_hours), "16 hours");
        assert_eq!(explicit_hours.format_with_max_unit(TimeUnit::Day), "2 days");
    }
}

#[cfg(test)]
mod variable_tests {
    use super::*;

    #[test]
    fn it_can_parse_a_plus_in_a_variable_string() {
        let variable = Variable::parse("$foo=x+1");
        assert_eq!(variable.unwrap().value, VariableValue::string("x+1"));
    }

    #[test]
    fn it_can_sum_iter_time_values() {
        let t1 = VariableValue::time(Time::Minute(1));
        let t2 = VariableValue::time(Time::Minute(1));
        let v = vec![t1, t2];
        let total: VariableValue = v.into_iter().sum();
        assert_eq!(total, VariableValue::time(Time::Minute(2)));
    }

    #[test]
    fn it_can_sum_iter_number_values() {
        let n1 = VariableValue::number(1.0);
        let n2 = VariableValue::number(1.0);
        let v = vec![n1, n2];
        let total: VariableValue = v.into_iter().sum();
        assert_eq!(total, VariableValue::number(2.0));
    }

    #[test]
    fn it_can_sum_iter_string_values() {
        let n1 = VariableValue::string("x");
        let n2 = VariableValue::string("y");
        let v = vec![n1, n2];
        let total: VariableValue = v.into_iter().sum();
        assert_eq!(total, VariableValue::string("xy"));
    }

    #[test]
    fn it_can_sum_iter_bool_values() {
        let n1 = VariableValue::boolean(false);
        let n2 = VariableValue::boolean(false);
        let n3 = VariableValue::boolean(true);
        let v = vec![n1, n2, n3];
        let total: VariableValue = v.into_iter().sum();
        assert_eq!(total, VariableValue::boolean(true));
    }

    #[test]
    fn it_can_add_time_values() {
        let t1 = VariableValue::time(Time::Minute(1));
        let t2 = VariableValue::time(Time::Minute(1));
        let total = t1 + t2;
        assert_eq!(total, VariableValue::time(Time::Minute(2)));
    }

    #[test]
    fn it_can_add_boolean_values() {
        assert_eq!(
            VariableValue::boolean(false) + VariableValue::boolean(false),
            VariableValue::boolean(false)
        );
        assert_eq!(
            VariableValue::boolean(false) + VariableValue::boolean(true),
            VariableValue::boolean(true)
        );
        assert_eq!(
            VariableValue::boolean(true) + VariableValue::boolean(false),
            VariableValue::boolean(true)
        );
        assert_eq!(
            VariableValue::boolean(true) + VariableValue::boolean(true),
            VariableValue::boolean(true)
        );
    }

    #[test]
    fn it_can_add_number_values() {
        let n1 = VariableValue::number(1.0);
        let n2 = VariableValue::number(1.0);
        let total = n1 + n2;
        assert_eq!(total, VariableValue::number(2.0));
    }

    #[test]
    fn it_can_add_number_references() {
        let n1 = VariableValue::number(1.0);
        let n2 = VariableValue::number(1.0);
        let total = n1 + &n2;
        assert_eq!(total, VariableValue::number(2.0));
    }

    #[test]
    fn it_can_add_mixed_types() {
        let n1 = VariableValue::number(1.0);
        let t2 = VariableValue::time(Time::Minute(1));
        let n3 = VariableValue::number(1.0);
        let t4 = VariableValue::time(Time::Minute(1));
        let total = n1 + t2 + n3 + t4;
        assert_eq!(
            total,
            VariableValue::Mixed(vec![
                VariableValue::number(2.0),
                VariableValue::time(Time::Minute(2))
            ])
        );
    }

    #[test]
    fn numbers_order_as_expected() {
        let n1 = VariableValue::number(1.0);
        let n2 = VariableValue::number(2.0);
        assert!(n1 < n2);

        let n1 = VariableValue::number(f64::NAN);
        let n2 = VariableValue::number(f64::NAN);
        assert_eq!(n1.cmp(&n2), Ordering::Equal);

        let n1 = VariableValue::number(1.0);
        let n2 = VariableValue::number(f64::NAN);
        assert_eq!(n1.cmp(&n2), Ordering::Less);

        let n1 = VariableValue::number(f64::NAN);
        let n2 = VariableValue::number(1.0);
        assert_eq!(n1.cmp(&n2), Ordering::Greater);
    }
}
