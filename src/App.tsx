import "./App.css";
import { HashRouter, Routes, Route, Navigate } from "react-router-dom";
import routes from "./route";

function App() {
  return (
    <main className="bg-gray-100 w-full h-full">
      <HashRouter>
        <Routes>
          <Route path="/" element={<Navigate to="/root/environments" />} />
          {routes.map((route) => (
            <Route
              key={route.path}
              path={route.path}
              element={<route.component />}
            />
          ))}
        </Routes>
      </HashRouter>
    </main>
  );
}

export default App;
