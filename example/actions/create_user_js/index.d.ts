// generated
declare namespace Ordinary {

interface Claims {
  user: number[],
  role: number,
}

        function setTokenClaims(username: string, claims: Claims): void;

interface User {
  username: string,
  comments: number[][],
  conversations: number[][],
  messages: number[][],
}

    function insertUser(user: User): number[]; 
}